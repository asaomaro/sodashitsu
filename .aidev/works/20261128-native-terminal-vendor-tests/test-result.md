# テスト結果 · 端末vendor単体検証

## 実行したもの

既存release target・固定依存・CARGO_NET_OFFLINE=true、1名のCargo担当で順次実行した。

| コマンド・構成 | passed | failed | ignored | filtered |
|---|---:|---:|---:|---:|
| `./scripts/smoke --terminal-vendor` VTE std/ANSI | 55 | 0 | 0 | 0 |
| 同 VTE no_std core | 35 | 0 | 0 | 0 |
| 同 VTE no_std/ANSI | 57 | 0 | 0 | 0 |
| 同 kernel default/serde | 150 | 0 | 0 | 0 |
| terminal `native_engine` / `native_parser` | 7 + 4 | 0 | 0 | 0 |
| terminal lib `live::tests::inline_png_` | 3 | 0 | 0 | 13 |
| terminal lib `live::tests::kitty_` | 7 | 0 | 0 | 9 |

vendor4構成は計297回の試験実行で、同名試験を構成ごとに含む。試験名の重複を除くvendor単体は208件（VTE58、kernel150）。既存の関連端末21件と、実入口の偽Cargo7ケースを確認した。全workspaceやserver/Webの一括合格を意味しない。

偽Cargoではlock不一致=exit1/起動0、Cargo非ゼロ=exit37/起動1、ignored・集計欠落・重複・不正形式=exit1/起動1、正常=exit0/起動4を確認した。`cargo fmt -- --check`と`git diff --check`はいずれもexit0。

## 受け入れ基準ごとの判定

- AC1: pass — 既存OSC6試験で16/17フィールド、構成別容量ちょうど/超過、BEL/ST、分割UTF-8、取消と同一parserの復帰を検査した。通常入口で全構成を実行。
- AC2: pass — window_titleで32/33件、最古除去、新しい32件の逆順popと既存の設定/reset/Noneを確認。
- AC3: pass — 固定lockと実vendor sourceで4構成を絞り込みなしに実行。既存6関数/タイトル試験の削除・skipなし。
- AC4: pass — native_engine/native_parserの既存11件、inline PNG3件、Kitty7件。単体の明示filter外は本ACの合格数へ含めていない。

## 失敗の証跡

coding内の偽Cargoによる入口確認で、fixture identity不一致でも既存の共通buildが先行した。実Cargoは未起動。以下は実出力で、identity mismatchの拒否そのものは正しく、起動回数が誤っていた。

```text
identity: exit=1, calls=1, expected=1/0
terminal-vendor: fixture lock identities absent from root lock: [('adler2', '999.999.999', 'registry+https://github.com/rust-lang/crates.io-index', '320119579fcad9c21884f5c4861d16174d0e06250625266f50fe6898340abefa')]
```

修正: `scripts/smoke`の`--terminal-vendor`を最初のcaseへ移し、共通build前に終了させた。修正前の観測はscratchのfake-check/identityログに保存。以前からのOSC6/タイトル1の失敗は前作業の生ログを参照し、この作業の新しい退行とは区別する。

## 起動確認（smoke）

コミット `5a2d433a` の外部worktree `/workspaces/sodashiitsu-rust-vendor-tests-smoke-5a2d433a` で、実ソースをそのworktreeへ向けて通常入口を起動した。既存release targetのみ共有。rootのaidev smokeで選択コマンドだけを一時設定し、finallyで正規configのバイトとSHA256（cc6b4c38785908e29fdeb5d12a5b3eca53c5d0a0ac1e08f0e6e4e096fca68fa9）を復元した。別worktreeの未コミット差分は0。4構成が各55/35/57/150成功、失敗/ignored/filtered各0、smoke exit0。起動確認での再実行を合格数へ重複加算しない。

初回は主担当の一時コマンドでPATHを引用せず、既存PATH中の空白が分割され `env: ‘Files/NVIDIA’: No such file or directory` とexit127になった。製品や試験を起動する前の確認用コマンドの誤りで、PATHを引用して同じ固定commitを再実行した。configは両回とも復元した。失敗ログも外部証跡へ保存した。

修正後のaidev smoke生出力:

```text
smoke: 20261128-native-terminal-vendor-tests
$ cd /workspaces/sodashiitsu-rust-vendor-tests-smoke-5a2d433a && env PATH="/home/asaomaro/.cargo/bin:$PATH" CARGO_NET_OFFLINE=true CARGO_TARGET_DIR=/workspaces/sodashiitsu-rust/target ./scripts/smoke --terminal-vendor

=== VTE std/ANSI ===
warning: resolver for the non root package will be ignored, specify resolver at the workspace root:
package:   /tmp/soda-terminal-vendor-ufnns24n/alacritty_terminal/Cargo.toml
workspace: /tmp/soda-terminal-vendor-ufnns24n/Cargo.toml
   Compiling vte v0.15.0 (/tmp/soda-terminal-vendor-ufnns24n/vte)
    Finished `release` profile [optimized] target(s) in 1.12s
     Running unittests /workspaces/sodashiitsu-rust-vendor-tests-smoke-5a2d433a/third_party/vte/src/lib.rs (/workspaces/sodashiitsu-rust/target/release/build/vte/ff6cb449a77ca862/out/vte-ff6cb449a77ca862)

running 55 tests
test ansi::tests::contrast ... ok
test ansi::tests::mixed_sync_escape ... ok
test ansi::tests::parse_control_attribute ... ok
test ansi::tests::parse_designate_g0_as_line_drawing ... ok
test ansi::tests::parse_designate_g1_as_line_drawing_and_invoke ... ok
test ansi::tests::parse_invalid_legacy_rgb_colors ... ok
test ansi::tests::parse_invalid_number ... ok
test ansi::tests::parse_invalid_rgb_colors ... ok
test ansi::tests::parse_osc104_reset_all_colors ... ok
test ansi::tests::parse_number_too_large ... ok
test ansi::tests::parse_osc104_reset_color ... ok
test ansi::tests::parse_osc4_set_color ... ok
test ansi::tests::parse_terminal_identity_csi ... ok
test ansi::tests::parse_osc104_reset_all_colors_no_semicolon ... ok
test ansi::tests::parse_terminal_identity_esc ... ok
test ansi::tests::parse_truecolor_attr ... ok
test ansi::tests::parse_valid_legacy_rgb_colors ... ok
test ansi::tests::parse_valid_number ... ok
test ansi::tests::parse_valid_rgb_colors ... ok
test ansi::tests::parse_zsh_startup ... ok
test ansi::tests::partial_sync_updates ... ok
test ansi::tests::sync_bsu_with_esu ... ok
test tests::c1s ... ok
test tests::csi_reset ... ok
test tests::csi_subparameters ... ok
test tests::dcs_reset ... ok
test tests::esc_reset ... ok
test tests::esc_reset_intermediates ... ok
test tests::execute_anywhere ... ok
test tests::intermediate_reset_on_dcs_exit ... ok
test tests::invalid_utf8 ... ok
test tests::kitty_lifecycle_is_byte_split_safe_and_other_strings_remain_ignored ... ok
test tests::osc_bell_terminated ... ok
test tests::osc_c0_st_terminated ... ok
test tests::osc_containing_string_terminator ... ok
test tests::params_buffer_filled_with_subparam ... ok
test tests::parse_csi_max_params ... ok
test tests::parse_csi_params_ignore_long_params ... ok
test tests::parse_csi_params_leading_semicolon ... ok
test tests::exceed_max_buffer_size ... ok
test tests::parse_csi_params_trailing_semicolon ... ok
test tests::parse_dcs ... ok
test tests::parse_dcs_max_params ... ok
test tests::parse_empty_osc ... ok
test tests::parse_long_csi_param ... ok
test tests::parse_osc ... ok
test tests::parse_osc_max_params ... ok
test tests::parse_osc_with_utf8_arguments ... ok
test tests::partial_invalid_utf8 ... ok
test tests::partial_invalid_utf8_split ... ok
test tests::partial_utf8 ... ok
test tests::partial_utf8_into_esc ... ok
test tests::partial_utf8_separating_utf8 ... ok
test tests::unicode ... ok
test ansi::tests::sync_bursts_buffer ... ok

test result: ok. 55 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

VTE std/ANSI: exit 0

=== VTE no_std core ===
warning: resolver for the non root package will be ignored, specify resolver at the workspace root:
package:   /tmp/soda-terminal-vendor-ufnns24n/alacritty_terminal/Cargo.toml
workspace: /tmp/soda-terminal-vendor-ufnns24n/Cargo.toml
   Compiling vte v0.15.0 (/tmp/soda-terminal-vendor-ufnns24n/vte)
    Finished `release` profile [optimized] target(s) in 1.18s
     Running unittests /workspaces/sodashiitsu-rust-vendor-tests-smoke-5a2d433a/third_party/vte/src/lib.rs (/workspaces/sodashiitsu-rust/target/release/build/vte/2c2e5533bdd34858/out/vte-2c2e5533bdd34858)

running 35 tests
test tests::build_with_fixed_size ... ok
test tests::c1s ... ok
test tests::csi_reset ... ok
test tests::csi_subparameters ... ok
test tests::dcs_reset ... ok
test tests::esc_reset ... ok
test tests::esc_reset_intermediates ... ok
test tests::exceed_max_buffer_size ... ok
test tests::exceed_fixed_osc_buffer_size ... ok
test tests::execute_anywhere ... ok
test tests::fixed_size_osc_containing_string_terminator ... ok
test tests::intermediate_reset_on_dcs_exit ... ok
test tests::invalid_utf8 ... ok
test tests::kitty_lifecycle_is_byte_split_safe_and_other_strings_remain_ignored ... ok
test tests::osc_bell_terminated ... ok
test tests::osc_c0_st_terminated ... ok
test tests::osc_containing_string_terminator ... ok
test tests::params_buffer_filled_with_subparam ... ok
test tests::parse_csi_max_params ... ok
test tests::parse_csi_params_ignore_long_params ... ok
test tests::parse_csi_params_leading_semicolon ... ok
test tests::parse_csi_params_trailing_semicolon ... ok
test tests::parse_dcs ... ok
test tests::parse_dcs_max_params ... ok
test tests::parse_empty_osc ... ok
test tests::parse_long_csi_param ... ok
test tests::parse_osc ... ok
test tests::parse_osc_max_params ... ok
test tests::parse_osc_with_utf8_arguments ... ok
test tests::partial_invalid_utf8 ... ok
test tests::partial_invalid_utf8_split ... ok
test tests::partial_utf8 ... ok
test tests::partial_utf8_into_esc ... ok
test tests::partial_utf8_separating_utf8 ... ok
test tests::unicode ... ok

test result: ok. 35 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

VTE no_std core: exit 0

=== VTE no_std/ANSI ===
warning: resolver for the non root package will be ignored, specify resolver at the workspace root:
package:   /tmp/soda-terminal-vendor-ufnns24n/alacritty_terminal/Cargo.toml
workspace: /tmp/soda-terminal-vendor-ufnns24n/Cargo.toml
   Compiling vte v0.15.0 (/tmp/soda-terminal-vendor-ufnns24n/vte)
    Finished `release` profile [optimized] target(s) in 1.43s
     Running unittests /workspaces/sodashiitsu-rust-vendor-tests-smoke-5a2d433a/third_party/vte/src/lib.rs (/workspaces/sodashiitsu-rust/target/release/build/vte/d7378569db607714/out/vte-d7378569db607714)

running 57 tests
test ansi::tests::mixed_sync_escape ... ok
test ansi::tests::parse_control_attribute ... ok
test ansi::tests::parse_designate_g1_as_line_drawing_and_invoke ... ok
test ansi::tests::parse_designate_g0_as_line_drawing ... ok
test ansi::tests::parse_invalid_legacy_rgb_colors ... ok
test ansi::tests::parse_invalid_number ... ok
test ansi::tests::parse_invalid_rgb_colors ... ok
test ansi::tests::parse_number_too_large ... ok
test ansi::tests::parse_osc104_reset_all_colors ... ok
test ansi::tests::parse_osc104_reset_all_colors_no_semicolon ... ok
test ansi::tests::parse_osc104_reset_color ... ok
test ansi::tests::parse_osc4_set_color ... ok
test ansi::tests::parse_terminal_identity_csi ... ok
test ansi::tests::parse_terminal_identity_esc ... ok
test ansi::tests::parse_truecolor_attr ... ok
test ansi::tests::parse_valid_legacy_rgb_colors ... ok
test ansi::tests::parse_valid_number ... ok
test ansi::tests::parse_valid_rgb_colors ... ok
test ansi::tests::parse_zsh_startup ... ok
test ansi::tests::partial_sync_updates ... ok
test ansi::tests::sync_bsu_with_esu ... ok
test tests::build_with_fixed_size ... ok
test tests::c1s ... ok
test tests::csi_reset ... ok
test tests::csi_subparameters ... ok
test tests::dcs_reset ... ok
test tests::esc_reset ... ok
test tests::esc_reset_intermediates ... ok
test tests::exceed_fixed_osc_buffer_size ... ok
test tests::exceed_max_buffer_size ... ok
test tests::execute_anywhere ... ok
test tests::fixed_size_osc_containing_string_terminator ... ok
test tests::intermediate_reset_on_dcs_exit ... ok
test tests::invalid_utf8 ... ok
test tests::kitty_lifecycle_is_byte_split_safe_and_other_strings_remain_ignored ... ok
test tests::osc_c0_st_terminated ... ok
test tests::osc_containing_string_terminator ... ok
test tests::params_buffer_filled_with_subparam ... ok
test tests::osc_bell_terminated ... ok
test tests::parse_csi_params_leading_semicolon ... ok
test tests::parse_csi_params_trailing_semicolon ... ok
test tests::parse_csi_max_params ... ok
test tests::parse_dcs ... ok
test tests::parse_dcs_max_params ... ok
test tests::parse_osc ... ok
test tests::parse_empty_osc ... ok
test tests::parse_osc_max_params ... ok
test tests::parse_osc_with_utf8_arguments ... ok
test tests::parse_csi_params_ignore_long_params ... ok
test tests::parse_long_csi_param ... ok
test tests::partial_invalid_utf8 ... ok
test tests::partial_invalid_utf8_split ... ok
test tests::partial_utf8 ... ok
test tests::partial_utf8_into_esc ... ok
test ansi::tests::sync_bursts_buffer ... ok
test tests::partial_utf8_separating_utf8 ... ok
test tests::unicode ... ok

test result: ok. 57 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

VTE no_std/ANSI: exit 0

=== kernel default ===
warning: resolver for the non root package will be ignored, specify resolver at the workspace root:
package:   /tmp/soda-terminal-vendor-ufnns24n/alacritty_terminal/Cargo.toml
workspace: /tmp/soda-terminal-vendor-ufnns24n/Cargo.toml
   Compiling vte v0.15.0 (/tmp/soda-terminal-vendor-ufnns24n/vte)
   Compiling alacritty_terminal v0.26.0 (/tmp/soda-terminal-vendor-ufnns24n/alacritty_terminal)
    Finished `release` profile [optimized] target(s) in 2.77s
     Running unittests /workspaces/sodashiitsu-rust-vendor-tests-smoke-5a2d433a/third_party/alacritty_terminal/src/lib.rs (/workspaces/sodashiitsu-rust/target/release/build/alacritty_terminal/91ec3c9de13499dc/out/alacritty_terminal-91ec3c9de13499dc)

running 150 tests
test grid::row::stamp_tests::cache_stamp_covers_every_mutable_access_and_value_clone_has_a_new_identity ... ok
test grid::row::stamp_tests::revision_rollover_never_reuses_a_cache_identity ... ok
test grid::row::stamp_tests::logical_serde_excludes_stamp_and_deserialization_gets_a_new_identity ... ok
test grid::storage::tests::indexing ... ok
test grid::storage::tests::grow_after_zero ... ok
test grid::storage::tests::rotate ... ok
test grid::storage::tests::grow_before_zero ... ok
test grid::storage::tests::initialize ... ok
test grid::storage::tests::rotate_wrap_zero ... ok
test grid::storage::tests::shrink_after_zero ... ok
test grid::storage::tests::shrink_before_and_after_zero ... ok
test grid::storage::tests::shrink_before_zero ... ok
test grid::storage::tests::shrink_then_grow ... ok
test grid::storage::tests::truncate_invisible_lines ... ok
test grid::storage::tests::truncate_invisible_lines_beginning ... ok
test grid::storage::tests::with_capacity ... ok
test grid::tests::accurate_size_hint ... ok
test grid::tests::grow_reflow ... ok
test grid::tests::grow_reflow_disabled ... ok
test grid::tests::grow_reflow_multiline ... ok
test grid::tests::scroll_down ... ok
test grid::tests::scroll_down_with_history ... ok
test grid::tests::scroll_up ... ok
test grid::tests::shrink_reflow ... ok
test grid::tests::shrink_reflow_disabled ... ok
test grid::tests::shrink_reflow_empty_cell_inside_line ... ok
test grid::tests::shrink_reflow_twice ... ok
test grid::tests::test_iter ... ok
test index::tests::add ... ok
test index::tests::add_clamp ... ok
test index::tests::add_grid_clamp ... ok
test index::tests::add_none_clamp ... ok
test index::tests::add_wrap ... ok
test index::tests::location_ordering ... ok
test index::tests::sub ... ok
test index::tests::sub_clamp ... ok
test index::tests::sub_grid_clamp ... ok
test index::tests::sub_none_clamp ... ok
test index::tests::sub_wrap ... ok
test selection::tests::across_adjacent_lines_upward_final_cell_exclusive ... ok
test selection::tests::between_adjacent_cells_left_to_right ... ok
test selection::tests::between_adjacent_cells_right_to_left ... ok
test selection::tests::block_is_empty ... ok
test selection::tests::block_selection ... ok
test selection::tests::line_selection ... ok
test selection::tests::range_intersection ... ok
test selection::tests::rotate_in_region_down ... ok
test selection::tests::rotate_in_region_up ... ok
test selection::tests::rotate_in_region_up_block ... ok
test selection::tests::selection_bigger_then_smaller ... ok
test selection::tests::semantic_selection ... ok
test selection::tests::simple_is_empty ... ok
test selection::tests::simple_selection ... ok
test selection::tests::single_cell_left_to_right ... ok
test selection::tests::single_cell_right_to_left ... ok
test term::cell::storage::tests::all_32_flag_bits_survive_promotion_clone_and_demotion ... ok
test term::cell::storage::tests::common_cells_are_16_bytes_and_keep_native_color_values ... ok
test term::cell::storage::tests::copy_on_write_isolates_colors_marks_and_high_flags ... ok
test term::cell::storage::tests::each_clone_releases_its_own_count ... ok
test term::cell::storage::tests::known_flags_stay_local_without_cloning_extra_data ... ok
test term::cell::storage::tests::none_and_some_empty_are_distinct_and_clearing_can_demote ... ok
test term::cell::storage::tests::cross_thread_mutation_does_not_change_shared_payload ... ok
test term::cell::storage::tests::restore_guard_recovers_after_panicking_shared_mutation ... ok
test term::cell::tests::cell_size_is_below_cap ... ok
test term::cell::storage::tests::weak_dissociation_and_panicking_demotion_restore_valid_storage ... ok
test term::cell::tests::line_length_works ... ok
test term::cell::tests::line_length_works_with_wrapline ... ok
test term::kitty_graphics::tests::chafa_padding_bits_preserve_raw_and_reject_bad_encoding ... ok
test term::kitty_graphics::tests::frame_and_command_budgets_release_and_recover ... ok
test term::kitty_graphics::tests::old_deadline_invalidates_open_replacement_and_new_frame_recovers ... ok
test term::search::tests::empty_match_multiline ... ok
test term::search::tests::anchored_empty ... ok
test term::search::tests::fullwidth_semantic ... ok
test term::search::tests::empty_match ... ok
test term::kitty_graphics::tests::strict_commands_and_recovery ... ok
test term::search::tests::empty_match_multibyte ... ok
test term::search::tests::fullwidth ... ok
test term::kitty_graphics::tests::png_preserves_rgba ... ok
test term::search::tests::include_linebreak_right ... ok
test term::search::tests::include_linebreak_left ... ok
test term::search::tests::end_on_multibyte_unicode ... ok
test term::search::tests::inline_word_search ... ok
test term::search::tests::leading_spacer ... ok
test term::search::tests::end_on_fullwidth ... ok
test term::search::tests::fullwidth_into_halfwidth_across_lines ... ok
test term::search::tests::multibyte_unicode ... ok
test term::search::tests::newline_breaking_semantic ... ok
test term::search::tests::greed_is_good ... ok
test term::kitty_graphics::tests::maximum_pixels_and_frame_payload_are_admitted ... ok
test term::search::tests::no_spacer_fullwidth_linewrap ... ok
test term::search::tests::fullwidth_across_lines ... ok
test term::search::tests::multiline ... ok
test term::search::tests::reverse_search_dead_recovery ... ok
test term::search::tests::regex_left ... ok
test term::search::tests::regex_right ... ok
test term::search::tests::singlecell_fullwidth ... ok
test term::search::tests::nested_regex ... ok
test term::search::tests::wrapping_into_fullwidth ... ok
test term::search::tests::no_match_left ... ok
test term::tests::block_selection_works ... ok
test term::search::tests::no_match_right ... ok
test term::tests::clearing_scrollback_resets_display_offset ... ok
test term::tests::clear_saved_lines ... ok
test term::tests::clearing_scrollback_sets_vi_cursor_into_viewport ... ok
test term::search::tests::skip_dead_cell ... ok
test term::search::tests::wrap_around_to_another_end ... ok
test term::search::tests::wrapping ... ok
test term::tests::clearing_viewport_keeps_history_position ... ok
test term::tests::clearing_viewport_with_vi_mode_keeps_history_position ... ok
test term::tests::damage_cursor_movements ... ok
test term::tests::input_line_drawing_character ... ok
test term::tests::line_selection_works ... ok
test term::kitty_graphics::tests::png_encoded_budget_rejects_high_entropy ... ok
test term::tests::parse_cargo_version ... ok
test term::search::tests::wide_without_spacer ... ok
test term::tests::scroll_display_page_up ... ok
test term::tests::semantic_selection_works ... ok
test term::tests::simple_selection_works ... ok
test term::tests::vi_cursor_keep_pos_on_scrollback_buffer ... ok
test term::tests::window_title ... ok
test vi_mode::tests::motion_bracket ... ok
test vi_mode::tests::motion_first_occupied ... ok
test tty::unix::test_get_pw_entry ... ok
test vi_mode::tests::motion_high_middle_low ... ok
test vi_mode::tests::motion_semantic_left_end ... ok
test term::tests::grid_serde ... ok
test vi_mode::tests::motion_semantic_left_start ... ok
test vi_mode::tests::motion_semantic_right_end ... ok
test term::tests::scroll_display_page_down ... ok
test term::tests::damage_public_usage ... ok
test vi_mode::tests::motion_semantic_right_start ... ok
test vi_mode::tests::motion_simple ... ok
test vi_mode::tests::motion_start_end ... ok
test vi_mode::tests::motion_word ... ok
test vi_mode::tests::scroll_over_bottom ... ok
test vi_mode::tests::scroll_over_top ... ok
test vi_mode::tests::scroll_semantic ... ok
test vi_mode::tests::scroll_word ... ok
test term::search::tests::nfa_compile_error ... ok
test vi_mode::tests::wide_semantic_char ... ok
test vi_mode::tests::scroll_simple ... ok
test vi_mode::tests::simple_wide ... ok
test vi_mode::tests::word_wide ... ok
test term::tests::shrink_lines_updates_inactive_cursor_pos ... ok
test vi_mode::tests::semantic_wide ... ok
test term::tests::full_damage ... ok
test term::tests::shrink_lines_updates_active_cursor_pos ... ok
test term::tests::grow_lines_updates_active_cursor_pos ... ok
test term::tests::grow_lines_updates_inactive_cursor_pos ... ok
test term::search::tests::runtime_cache_error ... ok

test result: ok. 150 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s

kernel default: exit 0
smoke: pass (exit 0)
```


## 未検証の穴（skip / 環境不足）

本作業はvendor library単体の4構成と既存の関連端末試験を対象とする。vendor example/integrationや全server/Web・全OSの合格は主張しない。

## 証跡の範囲

前作業の失敗ログ、今回の実入口・各関連試験・終了コード・tool返却はscratch `vendor-terminal-tests/` に保持し、配布用の証跡を本workのevidenceへ収録する。初期のfake検証には対象versionの選択ミスがあり、その初回ログは上書きされ、JSON保存helperの例外で最初のtool返却も失われた。この欠落を補完したとは扱わない。実不具合を検出したround1と修正後のfake/実試験のログは保存済み。製品ロジックの修正は無いため、production rollback buildによる負対照は対象外。
