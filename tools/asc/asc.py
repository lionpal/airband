import jwt,time,os,json,urllib.request,urllib.error
A='6836560813'
V='82ddd146-19f4-4f92-ad40-8e5981c4fd2b'   # version 1.2
G='65d4675b-58ee-45b1-b69a-1ef8c1aed259'   # beta group
BASE='https://api.appstoreconnect.apple.com'
def tok():
    n=int(time.time())
    return jwt.encode({'iss':os.environ['ASC_ISSUER_ID'],'iat':n,'exp':n+900,'aud':'appstoreconnect-v1'},open(os.path.expanduser(os.environ['ASC_KEY_PATH'])).read(),algorithm='ES256',headers={'kid':os.environ['ASC_KEY_ID']})
def send(m,p,body=None):
    q=urllib.request.Request(BASE+p,method=m,data=None if body is None else json.dumps(body).encode(),headers={'Authorization':'Bearer '+tok(),'Content-Type':'application/json'})
    try:
        r=urllib.request.urlopen(q).read()
        return json.loads(r) if r else {}
    except urllib.error.HTTPError as e:
        print('HTTP',e.code,[x.get('detail') for x in json.load(e).get('errors',[])]); return None
def get(p):
    return send('GET',p) or {'data':[]}
def build(n):
    d=get(f'/v1/builds?filter[app]={A}&filter[version]={n}')
    return d['data'][0] if d['data'] else None
