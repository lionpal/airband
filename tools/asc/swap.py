# usage: swap.py BUILDNUMBER  -- waits for the build to process, then puts it on version 1.2 in review
import sys,time
from asc import *
V=os.environ.get("V",V)
n=sys.argv[1]
for i in range(60):
    b=build(n)
    st=b and b['attributes']['processingState']; print('build',n,st,flush=True)
    if st and st!='PROCESSING': break
    time.sleep(30)
if st!='VALID': raise SystemExit('build not valid')
bid=b['id']
subs=get(f'/v1/reviewSubmissions?filter[app]={A}&filter[platform]=IOS')['data']
live=[x for x in subs if x['attributes']['state'] in ('WAITING_FOR_REVIEW','READY_FOR_REVIEW','IN_REVIEW','UNRESOLVED_ISSUES')]
print('submissions',[(x['id'],x['attributes']['state']) for x in live])
for x in live:
    if x['attributes']['state']=='IN_REVIEW': raise SystemExit('in review already; leave it')
    if x['attributes']['state']=='WAITING_FOR_REVIEW':
        r=send('PATCH',f"/v1/reviewSubmissions/{x['id']}",{'data':{'type':'reviewSubmissions','id':x['id'],'attributes':{'canceled':True}}}); print('cancel', r and r['data']['attributes']['state'])
for i in range(40):
    vs=get(f'/v1/appStoreVersions/{V}')['data']['attributes']['appVersionState']
    if vs in ('PREPARE_FOR_SUBMISSION','DEVELOPER_REJECTED','READY_FOR_REVIEW'): break
    time.sleep(10)
print('version',vs)
r=send('PATCH',f'/v1/appStoreVersions/{V}',{'data':{'type':'appStoreVersions','id':V,'relationships':{'build':{'data':{'type':'builds','id':bid}}}}}); print('build set',r is not None)
r=send('POST',f'/v1/betaGroups/{G}/relationships/builds',{'data':[{'type':'builds','id':bid}]}); print('testers',r is not None)
for i in range(30):
    subs=get(f'/v1/reviewSubmissions?filter[app]={A}&filter[platform]=IOS')['data']
    if not any(x['attributes']['state']=='CANCELING' for x in subs): break
    time.sleep(10)
ready=[x for x in subs if x['attributes']['state']=='READY_FOR_REVIEW']
s=ready[0]['id'] if ready else send('POST','/v1/reviewSubmissions',{'data':{'type':'reviewSubmissions','attributes':{'platform':'IOS'},'relationships':{'app':{'data':{'type':'apps','id':A}}}}})['data']['id']
items=get(f'/v1/reviewSubmissions/{s}/items')['data']
if not items:
    i=send('POST','/v1/reviewSubmissionItems',{'data':{'type':'reviewSubmissionItems','relationships':{'reviewSubmission':{'data':{'type':'reviewSubmissions','id':s}},'appStoreVersion':{'data':{'type':'appStoreVersions','id':V}}}}}); print('item',i is not None)
r=send('PATCH',f'/v1/reviewSubmissions/{s}',{'data':{'type':'reviewSubmissions','id':s,'attributes':{'submitted':True}}}); print('submitted', r and r['data']['attributes']['state'])
time.sleep(5)
v=get(f'/v1/appStoreVersions/{V}?include=build')
print('now',v['data']['attributes']['appVersionState'],[x['attributes'].get('version') for x in v.get('included',[])])
