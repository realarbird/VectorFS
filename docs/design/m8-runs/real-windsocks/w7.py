# Gate W7: twenty airports by a hash of their code; Esri's picture round one of its windsocks (the first by node), 0.3 m a pixel at zoom 19 or so.
import hashlib,gzip,io,math,os,runpy,contextlib,subprocess
from PIL import Image,ImageDraw
S='/tmp/claude-0/s/087324459038/scratchpad/'
with contextlib.redirect_stdout(io.StringIO()): g=runpy.run_path(S+'kbos/socks.py')
have={int(l.split(',')[0]) for l in gzip.open('/home/user/vfs-s5/crates/vfs-world/data/windsocks/windsocks.csv.gz','rt') if l[0]!='#'}
A=sorted((a for a,v in g['near'].items() if any(i in have for i,*_ in v)),key=lambda a:hashlib.sha256(a.encode()).hexdigest())[:20]
U='https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}'
def tile(z,x,y):
    f=f'{S}w7/{z}-{x}-{y}.jpg'
    if not os.path.exists(f): subprocess.run(['curl','-sS','-m','40','--retry','2','-A','map-query/1.0','-o',f,U.format(z=z,x=x,y=y)],check=True)
    return Image.open(f).convert('RGB')
Z=18; sheet=Image.new('RGB',(5*400,4*424))
for k,a in enumerate(A):
    i,p,q,w,t=min(v for v in g['near'][a] if v[0] in have); n=2**Z
    x=(p[1]+180)/360*n; y=(1-math.asinh(math.tan(math.radians(p[0])))/math.pi)/2*n
    big=Image.new('RGB',(768,768)); x0,y0=int(x)-1,int(y)-1
    for dx in range(3):
        for dy in range(3): big.paste(tile(Z,x0+dx,y0+dy),(256*dx,256*dy))
    cx,cy=(x-x0)*256,(y-y0)*256; mpp=156543.03*math.cos(math.radians(p[0]))/n; r=30/mpp
    im=big.crop((round(cx-r),round(cy-r),round(cx+r),round(cy+r))).resize((396,396),Image.LANCZOS)
    d=ImageDraw.Draw(im)
    for s in (-1,1): d.line((198+s*60,198,198+s*85,198),fill=(255,40,40),width=2); d.line((198,198+s*60,198,198+s*85),fill=(255,40,40),width=2)
    X,Y=(k%5)*400,(k//5)*424; sheet.paste(im,(X+2,Y+24)); ImageDraw.Draw(sheet).text((X+6,Y+6),f'{k+1} {a} node {i} {q:.0f} m from the runway',fill=(255,255,255)); print(k+1,a,i,[round(v,5) for v in p],round(q),len(g['near'][a]))
sheet.save(S+'w7/sheet.png')
