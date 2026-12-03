#!/usr/bin/env python3
"""Validate and summarize the migration acceptance ledger using exact fractions."""
import argparse
import json
import re
import sys
from fractions import Fraction
from pathlib import Path
from urllib.parse import quote

ROOT = Path(__file__).resolve().parents[1]
PARENT = '.aidev/works/20261115-native-sodashitsu/tasks.md'
INITIAL_IDS = frozenset(['T1.01', 'T1.02', 'T10.01', 'T10.02', 'T10.03', 'T10.04', 'T11.01', 'T11.02', 'T11.03', 'T12.01', 'T12.02', 'T13.01', 'T13.02', 'T13.03', 'T13.04', 'T2.01', 'T2.02', 'T2.03', 'T3.01', 'T3.02', 'T4.01', 'T4.02', 'T5.01', 'T5.02', 'T6.01', 'T6.02', 'T7.01', 'T7.02', 'T7.03', 'T7.04', 'T7.05', 'T7.06', 'T7.07', 'T7.08', 'T7.09', 'T7.10', 'T7.11', 'T7.12', 'T7.13', 'T7.14', 'T7.15', 'T7.16', 'T7.17', 'T8.01', 'T8.02', 'T8.03', 'T8.04', 'T8.05', 'T8.06', 'T8.07', 'T8.08', 'T8.09', 'T8.10', 'T8.11', 'T8.12', 'T8.13', 'T8.14', 'T8.15', 'T8.16', 'T8.17', 'T8.18', 'T8.19', 'T8.20', 'T9.01', 'T9.02', 'T9.03', 'T9.04'])


def fail(message):
    raise ValueError(message)


def pairs(items):
    result = {}
    for key, value in items:
        if key in result:
            fail(f'duplicate JSON key: {key}')
        result[key] = value
    return result


def string(value, label):
    if not isinstance(value, str) or not value.strip():
        fail(f'{label}: expected nonempty string')
    return value


def repo_path(value):
    value = string(value, 'path')
    path = Path(value)
    if path.is_absolute() or '..' in path.parts:
        fail(f'not a repository-relative path: {value}')
    target = (ROOT / path).resolve()
    if not target.is_relative_to(ROOT) or not target.is_file():
        fail(f'missing or outside repository: {value}')
    return value


def load(path):
    with open(path, encoding='utf-8') as f:
        return json.load(f, object_pairs_hook=pairs)


def validate(data, check_source_lines=True):
    if not isinstance(data, dict) or type(data.get('schemaVersion')) is not int or data['schemaVersion'] != 1:
        fail('unsupported schemaVersion')
    baseline = data['baseline']
    version = string(baseline['version'], 'baseline.version')
    if not isinstance(baseline.get('reason'), str) or (version == '2026-11-29-v1' and not baseline['reason'].strip()):
        fail('baseline.reason must be a string and nonempty for the initial baseline')
    string(data['as_of'], 'as_of')
    repo_path(data['source']['path'])
    rows = data['rows']
    if not isinstance(rows, list) or not rows:
        fail('rows must be a nonempty list')
    row_ids, milestone_ids = set(), set()
    total, complete, partial, unaccepted = Fraction(), 0, 0, 0
    accepted_milestones, milestone_count = 0, 0
    for row in rows:
        rid = string(row['id'], 'row.id')
        if rid in row_ids:
            fail(f'duplicate row id: {rid}')
        row_ids.add(rid)
        if row.get('weight') != '1/1':
            fail(f'{rid}: row weight must be 1/1')
        string(row['title'], f'{rid}.title')
        string(row['legacyStatus'], f'{rid}.legacyStatus')
        repo_path(row['source']['path'])
        if row['source']['path'] != PARENT:
            fail(f'{rid}: source must be the parent ledger')
        line = row['source']['line']
        if isinstance(line, bool) or not isinstance(line, int) or line < 1:
            fail(f'{rid}: invalid source line')
        milestones = row['milestones']
        if not isinstance(milestones, list) or not milestones:
            fail(f'{rid}: empty milestones')
        weight_sum, accepted = Fraction(), Fraction()
        for m in milestones:
            mid = string(m['id'], 'milestone.id')
            if mid in milestone_ids:
                fail(f'duplicate milestone id: {mid}')
            milestone_ids.add(mid)
            string(m['title'], f'{mid}.title')
            string(m['note'], f'{mid}.note')
            if 'progressNote' in m:
                string(m['progressNote'], f'{mid}.progressNote')
            if m['status'] not in ('accepted', 'remaining'):
                fail(f'{mid}: invalid status')
            weight = m['weight']
            if not isinstance(weight, str) or not re.fullmatch(r'[1-9][0-9]*/[1-9][0-9]*', weight):
                fail(f'{mid}: invalid rational weight')
            weight = Fraction(weight)
            weight_sum += weight
            evidence = m['evidence']
            if not isinstance(evidence, list) or (m['status'] == 'accepted' and not evidence):
                fail(f'{mid}: missing evidence')
            for path in evidence:
                repo_path(path)
            milestone_count += 1
            if m['status'] == 'accepted':
                accepted += weight
                accepted_milestones += 1
        if weight_sum != 1:
            fail(f'{rid}: weights sum to {weight_sum}, not 1')
        total += accepted
        complete += accepted == 1
        partial += 0 < accepted < 1
        unaccepted += accepted == 0
    # The parent ledger is the authoritative list of the original 67 IDs.
    parent = (ROOT / PARENT).read_text(encoding='utf-8')
    parent_ids = set(re.findall(r'^\|\s*(T\d+\.\d+)\s*\|', parent, re.M))
    if (not INITIAL_IDS <= row_ids
            or (check_source_lines and not parent_ids <= row_ids)
            or (version == '2026-11-29-v1' and (row_ids != INITIAL_IDS
                or (check_source_lines and parent_ids != INITIAL_IDS)))):
        fail(f'parent IDs mismatch: missing={sorted(parent_ids - row_ids)}, extra={sorted(row_ids - parent_ids)}')
    lines = parent.splitlines()
    for row in rows:
        line = row['source']['line']
        if check_source_lines and (line > len(lines) or not re.match(r'^\|\s*' + re.escape(row['id']) + r'\s*\|', lines[line - 1])):
            fail(f"{row['id']}: source line does not identify the row")
    return {'version': version, 'total': total, 'complete': complete, 'count': len(rows),
            'partial': partial, 'unaccepted': unaccepted,
            'accepted_milestones': accepted_milestones, 'milestone_count': milestone_count}


def compare(old, new):
    if old['baseline']['version'] != new['baseline']['version']:
        if not new['baseline']['reason'].strip():
            fail('baseline version change requires a reason')
        return False
    def definition(data):
        return {r['id']: (r['title'], {m['id']: (m['title'], m['note'], m['weight'])
                                      for m in r['milestones']}) for r in data['rows']}
    if definition(old) != definition(new):
        fail('definition changed without a baseline version change')
    return True


def percent(value, count):
    return f'{float(value / count * 100):.1f}%'


def link(path, label=None, fragment=''):
    # Report is located in docs/migration, regardless of caller's working directory.
    import os
    relative = os.path.relpath(ROOT / path, ROOT / 'docs/migration')
    return f'[{label or path}]({quote(relative, safe="/.-_~")}{fragment})'


def escape(value):
    return value.replace('|', r'\|').replace('\n', ' ')


def summary(stats):
    return (f"受入重み {float(stats['total']):.2f}/{stats['count']} "
            f"({percent(stats['total'], stats['count'])}）、完全受入 {stats['complete']}/{stats['count']} "
            f"({percent(Fraction(stats['complete']), stats['count'])})。"
            f"行内訳: 完全 {stats['complete']}、部分 {stats['partial']}、未受入 {stats['unaccepted']}。"
            f"段階: 受入済み {stats['accepted_milestones']}/{stats['milestone_count']} 件"
            '（件数は参考値。重み率の分母は行数）')


def render(data, stats, previous=None):
    out = ['# Rust移植の進捗', '', f"基準: {data['baseline']['version']}", '',
           f"集計時点: {data['as_of']}", '', summary(stats), '',
           '定義した受入範囲の達成度であり、工数や残り時間の割合ではありません。',
           '従来の完全受入率との差は新しい定義による再算定です。', '']
    if previous:
        prior, same = previous
        if same:
            delta = stats['total'] - prior['total']
            out += [f"同一基準の前回差: {delta} 行相当（{float(delta / stats['count'] * 100):+.1f}ポイント）。", '']
        else:
            out += [f"比較不能: 基準と受入状況の両方が変化し得るため、実績差と再算定効果を分離しません。 {summary(prior)} → {summary(stats)}。",
                    f"変更理由: {data['baseline']['reason']}", '']
    out += ['| ID | 行 | 得点 | 完全受入 | 根拠 |', '|---|---|---:|---|---|']
    for row in data['rows']:
        score = sum((Fraction(m['weight']) for m in row['milestones'] if m['status'] == 'accepted'), Fraction())
        source = link(row['source']['path'], '親台帳', f"#L{row['source']['line']}")
        evidence = '、'.join(link(p) for m in row['milestones'] if m['status'] == 'accepted' for p in m['evidence'])
        if evidence:
            source += '、' + evidence
        out.append(f"| {escape(row['id'])} | {escape(row['title'])} | {score} | {'はい' if score == 1 else 'いいえ'} | {source} |")
    out += ['', '## 受入済みの段階', '']
    for row in data['rows']:
        for m in row['milestones']:
            if m['status'] == 'accepted':
                evidence = '、'.join(link(p) for p in m['evidence'])
                out.append(f"- {row['id']} / {m['title']}（重み {m['weight']}）: {m.get('progressNote', m['note']).rstrip('。')}。根拠: {evidence}")
    out += ['', '## 未完了の段階', '']
    for row in data['rows']:
        pending = [m for m in row['milestones'] if m['status'] == 'remaining']
        if not pending:
            continue
        out.append(f"### {row['id']} {row['title']}")
        for m in pending:
            evidence = '、'.join(link(p) for p in m['evidence']) or 'なし'
            out.append(f"- {m['title']}（重み {m['weight']}）: {m.get('progressNote', m['note']).rstrip('。')}。根拠: {evidence}")
        out.append('')
    return '\n'.join(out) + '\n'


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--data')
    parser.add_argument('--previous')
    parser.add_argument('--json', action='store_true')
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    data = load(args.data or ROOT / 'docs/migration/progress.json')
    stats = validate(data)
    previous = None
    if args.previous:
        old = load(args.previous)
        prior = validate(old, check_source_lines=False)
        previous = prior, compare(old, data)
    if args.check:
        if args.data is None:
            doc = (ROOT / 'docs/migration/progress.md').read_text(encoding='utf-8')
            start, end = '<!-- migration-progress:start -->', '<!-- migration-progress:end -->'
            if doc.count(start) != 1 or doc.count(end) != 1:
                fail('progress.md: missing or duplicate generation markers')
            before, rest = doc.split(start, 1)
            generated, after = rest.split(end, 1)
            if generated.strip() != render(data, stats).strip():
                fail('progress.md: generated section differs from ledger')
        print('OK: ' + summary(stats))
    elif args.json:
        result = {'baseline': stats['version'], 'as_of': data['as_of'],
                  'accepted_weight': str(stats['total']), 'rows': stats['count'],
                  'complete_rows': stats['complete'], 'partial_rows': stats['partial'],
                  'unaccepted_rows': stats['unaccepted'],
                  'accepted_milestones': stats['accepted_milestones'],
                  'total_milestones': stats['milestone_count'],
                  'accepted_percent': float(stats['total'] / stats['count'] * 100),
                  'complete_percent': float(Fraction(stats['complete'], stats['count']) * 100)}
        if previous:
            prior, same = previous
            result['comparison'] = {'kind': 'progress' if same else 'incomparable',
                                    'previous_weight': str(prior['total']), 'previous_rows': prior['count'],
                                    'current_weight': str(stats['total']), 'current_rows': stats['count']}
        print(json.dumps(result, ensure_ascii=False, indent=2))
    else:
        print(render(data, stats, previous), end='')


if __name__ == '__main__':
    try:
        main()
    except (ValueError, KeyError, TypeError, OSError, ZeroDivisionError, AttributeError, IndexError) as exc:
        print(f'error: {exc}', file=sys.stderr)
        sys.exit(1)
