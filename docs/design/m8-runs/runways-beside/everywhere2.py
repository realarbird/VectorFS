"""Every record of class "runway", with its line, sources and tags. What's read of the big columns isn't kept, only the runways are, in
overture/runways.jsonl; done groups are listed in overture/done.txt, so none is read twice."""
import sys,json,os; sys.path.insert(0,'SIDE'.replace('SIDE','SIDE'))
import overture as o, pyarrow.parquet as pq
size={k:s for k,s,e in o.files()}; done=set(open(o.D+'done.txt').read().split('\n')) if os.path.exists(o.D+'done.txt') else set()
got=0; n=0; last=None
class Once(o.Remote):
    def read(self,k=-1):
        global got
        k=self.size-self.at if k is None or k<0 else min(k,self.size-self.at)
        if k<=0: return b''
        import re,urllib.request,urllib.parse
        name=o.P+'%s_%d_%d'%(re.search(r'part-(\d+)',self.key)[1],self.at,self.at+k)
        if os.path.exists(name): d=open(name,'rb').read()
        else:
            for again in range(4):
                try:
                    r=urllib.request.Request(o.B+urllib.parse.quote(self.key),headers={'Range':'bytes=%d-%d'%(self.at,self.at+k-1),'User-Agent':'python-urllib'})
                    with urllib.request.urlopen(r,timeout=120) as f: d=f.read()
                    assert len(d)==k; break
                except Exception as e:
                    print('again',e,flush=True); import time; time.sleep(5*2**again)
            else: raise SystemExit('gave up')
            got+=k
        self.at+=k; return d
with open(o.D+'runways.jsonl','a') as out, open(o.D+'done.txt','a') as marks:
    for k,g,c in json.load(open(o.D+'groups.json')):
        key='%s %d'%(k.split('/')[-1],g)
        if key in done: continue
        if k!=last: f=pq.ParquetFile(Once(k,size[k])); last=k; print(k.split('part-')[1][:5],n,'%.0f MB'%(got/1e6),flush=True)
        cl=f.read_row_group(g,columns=['class']).column('class').to_pylist()
        t=f.read_row_group(g,columns=['id','class','geometry','sources.list.element.dataset','sources.list.element.record_id','sources.list.element.update_time','source_tags']).filter([x=='runway' for x in cl])
        assert t.num_rows==c
        for r in t.to_pylist():
            r['geometry']=r['geometry'].hex(); out.write(json.dumps(r)+'\n'); n+=1
        out.flush(); marks.write(key+'\n'); marks.flush()
print(n,'runways','%.0f MB'%(got/1e6))
