import sys,time
from asc import *
n=sys.argv[1]
for i in range(60):
    b=build(n)
    st=b['attributes']['processingState'] if b else 'missing'
    print(time.strftime('%H:%M:%S'),n,st,flush=True)
    if st=='VALID': break
    time.sleep(30)
else: sys.exit('not valid in 30 min')
r=send('POST',f'/v1/betaGroups/{G}/relationships/builds',{'data':[{'type':'builds','id':b['id']}]})
print('added to group' if r is not None else 'add failed')
