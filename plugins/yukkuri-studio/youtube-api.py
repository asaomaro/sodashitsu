#!/usr/bin/env python3
"""Studio専用JSONブリッジ。OAuthの値を標準出力へ出さない。POSTの自動再試行はしない。"""
import importlib.util
import json
import re
import sys
from pathlib import Path

FORCE = 'https://www.googleapis.com/auth/youtube.force-ssl'
READ = 'https://www.googleapis.com/auth/youtube.readonly'
FULL = 'https://www.googleapis.com/auth/youtube'


def comment(item):
    s = item.get('snippet', {})
    return dict(id=item['id'], text=s.get('textOriginal', s.get('textDisplay', '')), author=s.get('authorDisplayName', ''),
                authorChannelId=s.get('authorChannelId', {}).get('value', ''), publishedAt=s.get('publishedAt', ''),
                updatedAt=s.get('updatedAt', ''), likeCount=s.get('likeCount'), parentId=s.get('parentId', ''))


def perform(data, u, stage):
    op = data.get('operation')
    vid = data.get('videoId', '')
    if op not in ('playlists', 'playlist-items', 'summaries') and not re.fullmatch(r'[A-Za-z0-9_-]{11}', vid):
        raise ValueError('YouTube動画IDが不正です')
    scopes = u.scopes()
    if not scopes.intersection({FORCE, READ, FULL}):
        raise ValueError('視聴情報の取得には読み取り権限が必要です。既存のupload.py auth --helpで認可方法を確認してください')
    def api(path, params, body=None, method=None):
        verb=method or ('POST' if body is not None else 'GET')
        try:
            if verb!='GET':stage['attempted']=True
            result=u.yt(verb, path, params, body, 'StudioのYouTube連携')
            if verb!='GET':stage['writeSucceeded']=True
            return result
        except u.Fail as e:
            if verb!='GET' and re.search(r'HTTP (400|401|403|404|410|422|429)\b', str(e)):
                stage['attempted'] = bool(stage.get('writeSucceeded'))
            raise
    def owned():
        videos = api('videos', {'part': 'snippet,statistics,status', 'id': vid}).get('items', [])
        if len(videos) != 1 or videos[0].get('id') != vid:
            raise ValueError('動画が見つからないか、閲覧権限がありません')
        channels = api('channels', {'part': 'id', 'mine': 'true'}).get('items', [])
        v = videos[0]
        channel = v['snippet']['channelId']
        return v, channel, any(c.get('id') == channel for c in channels)
    def own_channels():
        return {c['id'] for c in api('channels', {'part': 'id', 'mine': 'true'}).get('items', [])}
    def playlists():
        rows, token = [], ''
        for _ in range(2):
            params = dict(part='snippet,contentDetails,status', mine='true', maxResults=50)
            if token:
                params['pageToken'] = token
            page = api('playlists', params)
            for item in page.get('items', []):
                rows.append(dict(id=item['id'], title=item['snippet'].get('title', ''), channelId=item['snippet']['channelId'],
                                 itemCount=item.get('contentDetails', {}).get('itemCount'), privacy=item.get('status', {}).get('privacyStatus', '')))
            token = page.get('nextPageToken', '')
            if not token:
                break
        return rows, bool(token)
    def matching_items(pid):
        rows, token = [], ''
        while True:
            params=dict(part='snippet,contentDetails',playlistId=pid,videoId=vid,maxResults=50)
            if token:params['pageToken']=token
            page=api('playlistItems',params);rows.extend(page.get('items',[]));token=page.get('nextPageToken','')
            if not token:return rows
    if op == 'summaries':
        ids=data.get('videoIds',[])
        if not isinstance(ids,list) or not 1<=len(ids)<=50 or any(not isinstance(v,str) or not re.fullmatch(r'[A-Za-z0-9_-]{11}',v) for v in ids):
            raise ValueError('集計対象の動画IDが不正です')
        channels=own_channels();videos=api('videos',dict(part='snippet,statistics,status',id=','.join(ids))).get('items',[])
        by_id={v['id']:v for v in videos};lists,partial=playlists();members={}
        for p in lists:
            present=set();token='';unknown=False
            try:
                for _ in range(20):
                    params=dict(part='contentDetails',playlistId=p['id'],maxResults=50)
                    if token:params['pageToken']=token
                    page=api('playlistItems',params);present.update(i.get('contentDetails',{}).get('videoId') for i in page.get('items',[]));token=page.get('nextPageToken','')
                    if not token:break
                unknown=bool(token)
            except u.Fail:
                unknown=True
            members[p['id']]=(present,unknown)
        result=[]
        for video_id in ids:
            v=by_id.get(video_id)
            if not v:result.append(dict(videoId=video_id,available=False));continue
            result.append(dict(videoId=video_id,available=True,title=v['snippet'].get('title',''),channelId=v['snippet']['channelId'],statistics={k:v.get('statistics',{}).get(k) for k in ('viewCount','commentCount','likeCount')},
                        memberships=[dict(p,membership='member' if video_id in members[p['id']][0] else 'unknown' if members[p['id']][1] else 'absent') for p in lists]))
        return dict(videos=result,playlists=lists,partial=partial)
    if op == 'membership-change':
        if FORCE not in scopes:raise ValueError('所属変更にはyoutube.force-ssl権限が必要です')
        _,_,owner=owned()
        if not owner:raise ValueError('対象動画の所有チャンネルを確認できません')
        baseline=data.get('baseline',[]);desired=data.get('playlistIds',[])
        if not isinstance(baseline,list) or not isinstance(desired,list) or len(baseline)>100:raise ValueError('所属変更の対象が不正です')
        scope={p['id'] for p in baseline}
        if len(scope)!=len(baseline) or any(not re.fullmatch(r'[A-Za-z0-9_-]{1,128}',p) for p in scope) or not set(desired)<=scope:raise ValueError('所属変更のリスト対応が不正です')
        channels=own_channels()
        for start in range(0,len(baseline),50):
            owned_lists=api('playlists',dict(part='snippet',id=','.join(p['id'] for p in baseline[start:start+50]))).get('items',[])
            if {p['id'] for p in owned_lists}!={p['id'] for p in baseline[start:start+50]} or any(p['snippet']['channelId'] not in channels for p in owned_lists):raise ValueError('変更対象のプレイリストの所有者を確認できません')
        current={p['id']:matching_items(p['id']) for p in baseline}
        if any(bool(current[p['id']])!=(p['membership']=='member') for p in baseline):raise ValueError('所属状況が取得時から変わりました。再取得して変更内容を確認してください')
        changes=[];added={}
        for pid in desired:
            if current[pid]:continue
            item=api('playlistItems',{'part':'snippet'},{'snippet':{'playlistId':pid,'resourceId':{'kind':'youtube#video','videoId':vid}}})
            if not item.get('id'):raise ValueError('追加先への登録結果を確認できません。元の所属は削除しません')
            added[pid]=item['id'];changes.append(dict(action='add',playlistId=pid,itemId=item['id']))
        for pid in desired:
            found=matching_items(pid)
            if not found and pid in added:found=api('playlistItems',dict(part='snippet,contentDetails',id=added[pid])).get('items',[])
            if not any(i.get('snippet',{}).get('playlistId')==pid and i.get('contentDetails',{}).get('videoId',i.get('snippet',{}).get('resourceId',{}).get('videoId'))==vid for i in found):raise ValueError('変更先の登録を確認できないため元の所属は削除しません')
        for pid,items in current.items():
            if pid in desired:continue
            for item in items:
                if item.get('snippet',{}).get('playlistId')!=pid or item.get('contentDetails',{}).get('videoId')!=vid:raise ValueError('削除対象のリスト項目が一致しません')
                api('playlistItems',{'id':item['id']},method='DELETE');changes.append(dict(action='remove',playlistId=pid,itemId=item['id']))
        for pid in scope:
            found=matching_items(pid)
            if bool(found)!=(pid in desired):raise ValueError('所属変更後の状態を確認できません。登録先を再取得してください')
        return dict(videoId=vid,playlistIds=desired,scopeIds=list(scope),changes=changes)
    if op == 'playlists':
        rows, partial = playlists()
        return dict(playlists=rows, partial=partial)
    if op in ('playlist-items', 'playlist-add'):
        pid = data.get('playlistId', '')
        if not re.fullmatch(r'[A-Za-z0-9_-]{1,128}', pid):
            raise ValueError('プレイリストIDが不正です')
        lists = api('playlists', dict(part='snippet,status,contentDetails', id=pid)).get('items', [])
        if len(lists) != 1 or lists[0].get('id') != pid or lists[0]['snippet']['channelId'] not in own_channels():
            raise ValueError('認可済みチャンネルのプレイリストを確認できません')
        if op == 'playlist-items':
            params = dict(part='snippet,contentDetails', playlistId=pid, maxResults=50)
            if data.get('pageToken'):
                params['pageToken'] = data['pageToken']
            page = api('playlistItems', params)
            return dict(playlistId=pid, itemCount=lists[0].get('contentDetails', {}).get('itemCount'), items=[dict(id=i['id'], videoId=i.get('contentDetails', {}).get('videoId', ''),
                        title=i.get('snippet', {}).get('title', ''), position=i.get('snippet', {}).get('position')) for i in page.get('items', [])],
                        nextPageToken=page.get('nextPageToken', ''))
        if FORCE not in scopes:
            raise ValueError('プレイリスト追加にはyoutube.force-ssl権限の認可が必要です')
        _, _, owner = owned()
        if not owner:
            raise ValueError('対象動画の所有チャンネルを確認できません')
        existing = api('playlistItems', dict(part='id', playlistId=pid, videoId=vid, maxResults=1)).get('items', [])
        if existing:
            return dict(videoId=vid, playlistId=pid, itemId=existing[0]['id'], alreadyPresent=True)
        stage['attempted'] = True
        item = api('playlistItems', {'part': 'snippet'}, {'snippet': {'playlistId': pid, 'resourceId': {'kind': 'youtube#video', 'videoId': vid}}})
        if not item.get('id'):
            raise ValueError('プレイリストへの追加結果を確認できません')
        return dict(videoId=vid, playlistId=pid, itemId=item['id'], alreadyPresent=False)
    if op == 'playlist-memberships':
        rows, partial = playlists()
        for row in rows:
            try:
                items = api('playlistItems', dict(part='id', playlistId=row['id'], videoId=vid, maxResults=1)).get('items', [])
                row.update(membership='member' if items else 'absent', itemId=items[0]['id'] if items else '')
            except u.Fail:
                row['membership'] = 'unknown'
        return dict(videoId=vid, playlists=rows, partial=partial)
    if op == 'refresh':
        v, channel, owner = owned()
        stats = {k: v.get('statistics', {}).get(k) for k in ('viewCount', 'likeCount', 'commentCount')}
        result = dict(videoId=vid, title=v['snippet'].get('title', ''), channelId=channel, owner=owner,
                      canReply=owner and FORCE in scopes, statistics=stats, comments=[], nextPageToken='')
        params = dict(part='snippet,replies', videoId=vid, maxResults=50, order='time', textFormat='plainText')
        if data.get('pageToken'):
            params['pageToken'] = data['pageToken']
        try:
            page = api('commentThreads', params)
            for t in page.get('items', []):
                s = t['snippet']
                if s.get('videoId') != vid:
                    raise ValueError('コメントの動画IDが一致しません')
                c = comment(s['topLevelComment'])
                c.update(replyCount=s.get('totalReplyCount', 0), replies=[comment(r) for r in t.get('replies', {}).get('comments', [])])
                result['comments'].append(c)
            result['nextPageToken'] = page.get('nextPageToken', '')
        except u.Fail as e:
            result['commentsError'] = str(e)
        return result
    cid = data.get('commentId', '')
    if not re.fullmatch(r'[A-Za-z0-9_.-]{1,256}', cid):
        raise ValueError('コメントIDが不正です')
    parent = api('comments', dict(part='snippet', id=cid, textFormat='plainText')).get('items', [])
    if len(parent) != 1 or parent[0].get('id') != cid or parent[0]['snippet'].get('videoId') != vid or parent[0]['snippet'].get('parentId'):
        raise ValueError('返信先が対象動画の親コメントであることを確認できません')
    if op in ('replies', 'reconcile'):
        replies, token = [], ''
        for _ in range(10):
            params = dict(part='snippet', parentId=cid, maxResults=100, textFormat='plainText')
            if token:
                params['pageToken'] = token
            page = api('comments', params)
            replies.extend(comment(r) for r in page.get('items', []))
            token = page.get('nextPageToken', '')
            if not token:
                break
        return dict(videoId=vid, commentId=cid, replies=replies, repliesPartial=bool(token))
    if op != 'reply':
        raise ValueError('YouTube操作が不正です')
    if FORCE not in scopes:
        raise ValueError('返信にはyoutube.force-ssl権限が必要です。既存のupload.py auth --captionsで利用者が認可してください')
    _, channel, owner = owned()
    if not owner:
        raise ValueError('認可済みチャンネルが対象動画の所有者ではありません')
    if comment(parent[0])['text'] != data.get('parentText') or parent[0]['snippet'].get('updatedAt', '') != data.get('parentUpdatedAt', ''):
        raise ValueError('コメントが更新されています。再取得して返信案を確認してください')
    text = data.get('text', '').strip()
    if not text or len(text) > 5000:
        raise ValueError('返信は1〜5000文字で入力してください')
    stage['attempted'] = True
    reply = api('comments', {'part': 'snippet'}, {'snippet': {'parentId': cid, 'textOriginal': text}})
    if not reply.get('id') or reply.get('snippet', {}).get('parentId') != cid:
        raise ValueError('返信の送信結果を確認できません')
    return dict(videoId=vid, commentId=cid, reply=comment(reply), channelId=channel)


def main():
    stage = {'attempted': False}
    try:
        root = Path(sys.argv[1]).resolve()
        path = (root / 'skills/video/youtube-upload/upload.py').resolve()
        if not path.is_relative_to(root):
            raise ValueError('YouTube認証モジュールがPJ外を参照しています')
        if not path.is_file():
            raise ValueError('PJ内に既存のYouTube認証モジュールがありません')
        spec = importlib.util.spec_from_file_location('studio_youtube_upload', path)
        u = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(u)
        data = json.loads(sys.stdin.buffer.read(65537))
        result = perform(data, u, stage)
        print(json.dumps(dict(ok=True, result=result), ensure_ascii=False))
    except Exception as e:
        # Known API/setup messages contain no OAuth payload; other exceptions are never echoed.
        known = isinstance(e, ValueError) or ('u' in locals() and hasattr(u, 'Fail') and isinstance(e, u.Fail))
        message = str(e)[:1000] if known else 'YouTubeとの通信または保存処理に失敗しました。送信結果を確認してください'
        print(json.dumps(dict(ok=False, attempted=stage['attempted'], error=message), ensure_ascii=False))


if __name__ == '__main__':
    main()
