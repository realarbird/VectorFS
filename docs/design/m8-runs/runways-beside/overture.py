"""Reads parts of Overture Maps' release 2026-12-16.0 (base/infrastructure), each range once: kept in overture/parts with its place in
the file's name. One request at a time."""
import os,re,sys,hashlib,urllib.request,io
D='SIDE/overture/'; P=D+'parts/'; os.makedirs(P,exist_ok=True)
B='https://overturemaps-us-west-2.s3.us-west-2.amazonaws.com/'
def files():
    x=open(D+'list.xml').read()
    return [(k,int(s),e) for k,e,s in re.findall(r'<Key>([^<]+)</Key>.*?<ETag>&quot;([^&]+)&quot;</ETag>.*?<Size>(\d+)</Size>',x)]
total=[0,0]
def ranged(key,a,b):
    """Bytes a to b, b not included."""
    n=P+'%s_%d_%d'%(re.search(r'part-(\d+)',key)[1],a,b)
    if not os.path.exists(n):
        r=urllib.request.Request(B+urllib.parse.quote(key),headers={'Range':'bytes=%d-%d'%(a,b-1),'User-Agent':'python-urllib'})
        with urllib.request.urlopen(r,timeout=120) as f: data=f.read()
        assert len(data)==b-a,(len(data),b-a)
        open(n+'.new','wb').write(data); os.rename(n+'.new',n); total[0]+=1; total[1]+=len(data)
    return open(n,'rb').read()
class Remote(io.RawIOBase):
    def __init__(self,key,size): self.key,self.size,self.at=key,size,0
    def readable(self): return True
    def seekable(self): return True
    def tell(self): return self.at
    def seek(self,o,w=0): self.at={0:o,1:self.at+o,2:self.size+o}[w]; return self.at
    def read(self,n=-1):
        n=self.size-self.at if n is None or n<0 else min(n,self.size-self.at)
        if n<=0: return b''
        d=ranged(self.key,self.at,self.at+n); self.at+=n; return d
