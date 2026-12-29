import sys,subprocess,math
from PIL import Image, ImageChops
F="/tmp/claude-0/s/624733534552/scratchpad/flash"
for name,box in [("real 5K ground",(0,1600,5120,2880)),("real 5K, all",(0,0,5120,2880))]:
    im=Image.open(F+"/fs/real-5k-3v/01-kjac-final-north.png").convert("RGB").crop(box); w,h=im.size[0]//256*256,im.size[1]//256*256; im=im.crop((0,0,w,h))
    open(F+"/bc7t/in.raw","wb").write(im.tobytes()); print(name,(w,h),subprocess.run([F+"/bc7t/run",F+"/bc7t/in.raw",str(w),str(h),F+"/bc7t/out.bc7"],capture_output=True,text=True).stdout.strip())
    d=open(F+"/bc7t/out.bc7","rb").read(); out=Image.new("RGB",(w,h)); n=0; alpha=set()
    for ty in range(h//256):
        for tx in range(w//256):
            t=Image.frombytes("RGBA",(256,256),d[n*65536:(n+1)*65536],"bcn",(7,"BC7")); n+=1; alpha|=set(t.getchannel("A").getextrema()); out.paste(t.convert("RGB"),(tx*256,ty*256))
    df=ImageChops.difference(im,out); hs=df.histogram(); tot=sum(hs); hh=[sum(hs[c*256+v] for c in range(3)) for v in range(256)]
    se=sum(v*v*k for v,k in enumerate(hh)); print(f"  Pillow's decoder: {10*math.log10(255**2/(se/tot)):.1f} dB, {100*sum(hh[9:])/tot:.3f}% off by over 8, {100*sum(hh[13:])/tot:.4f}% by over 12, most {max(v for v,k in enumerate(hh) if k)}, alpha {alpha}")
    # seams: values on the tiles' edges against those inside
    px=df.convert("L"); import array
    e=[0,0];i=[0,0]
    b=df.tobytes()
    for y in range(h):
        ey=y%256 in(0,255); row=b[y*w*3:(y+1)*w*3]
        if ey: e[0]+=sum(v*v for v in row); e[1]+=len(row)
        elif y%16==5: i[0]+=sum(v*v for v in row); i[1]+=len(row)
    print(f"  rows on the pictures' edges: {math.sqrt(e[0]/e[1]):.3f} off on average (square mean), rows inside {math.sqrt(i[0]/i[1]):.3f}")
