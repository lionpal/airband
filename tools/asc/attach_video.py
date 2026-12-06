import sys, os, hashlib, json, time, urllib.request
sys.path.insert(0, '/Volumes/t5-Ruvmnn/airband-logs/asc')
from asc import get, send

path = sys.argv[1]
mode = sys.argv[2]  # attach | notes | status
v = open('/Volumes/t5-Ruvmnn/airband-logs/asc/v13.id').read().strip()
rd = get(f'/v1/appStoreVersions/{v}/appStoreReviewDetail')['data']
rid = rd['id']
LINE = 'A screen recording of first launch through the demo is attached.'

if mode == 'status':
    d = get(f'/v1/appStoreVersions/{v}')['data']['attributes']
    print(d['versionString'], d.get('appStoreState'), d.get('appVersionState'))
    a = get(f'/v1/appStoreReviewDetails/{rid}/appStoreReviewAttachments')
    print([(x['id'], x['attributes']['fileName'], x['attributes'].get('fileSize'), x['attributes'].get('assetDeliveryState')) for x in a['data']])
    print(repr(rd['attributes']['notes'][-200:]))
elif mode == 'attach':
    data = open(path, 'rb').read()
    r = send('POST', '/v1/appStoreReviewAttachments', {'data': {'type': 'appStoreReviewAttachments',
        'attributes': {'fileName': os.path.basename(path), 'fileSize': len(data)},
        'relationships': {'appStoreReviewDetail': {'data': {'type': 'appStoreReviewDetails', 'id': rid}}}}})
    if r is None:
        sys.exit('reserve refused')
    aid = r['data']['id']
    print('reserved', aid)
    for op in r['data']['attributes']['uploadOperations']:
        chunk = data[op['offset']:op['offset'] + op['length']]
        q = urllib.request.Request(op['url'], method=op['method'], data=chunk,
                                   headers={h['name']: h['value'] for h in (op.get('requestHeaders') or [])})
        urllib.request.urlopen(q).read()
    print('uploaded', len(r['data']['attributes']['uploadOperations']), 'parts')
    c = send('PATCH', f'/v1/appStoreReviewAttachments/{aid}', {'data': {'type': 'appStoreReviewAttachments', 'id': aid,
        'attributes': {'uploaded': True, 'sourceFileChecksum': hashlib.md5(data).hexdigest()}}})
    if c is None:
        sys.exit('commit refused')
    for i in range(20):
        s = get(f'/v1/appStoreReviewAttachments/{aid}')['data']['attributes'].get('assetDeliveryState')
        print('state', s)
        if s and s.get('state') in ('COMPLETE', 'FAILED'):
            break
        time.sleep(5)
elif mode == 'notes':
    notes = rd['attributes']['notes']
    if LINE in notes:
        print('already there')
    else:
        r = send('PATCH', f'/v1/appStoreReviewDetails/{rid}', {'data': {'type': 'appStoreReviewDetails', 'id': rid,
            'attributes': {'notes': notes.rstrip('\n') + '\n\n' + LINE}}})
        print('notes changed' if r is not None else 'notes refused')
