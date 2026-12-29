import sys
from PIL import Image, ImageChops
import hashlib
for a,b in zip(sys.argv[1::2],sys.argv[2::2]):
    x,y=Image.open(a).convert("RGB"),Image.open(b).convert("RGB")
    d=ImageChops.difference(x,y); box=d.getbbox()
    if box is None: print("the same", x.size, a.split("/")[-2], b.split("/")[-2]); continue
    g=d.convert("L"); h=g.histogram(); n=sum(h); print(f"{a.split('/')[-2]} / {b.split('/')[-2]}: {100*(n-h[0])/n:.4f}% of dots differ, {100*sum(h[9:])/n:.4f}% by over 8, most {max(i for i,v in enumerate(h) if v)}, in {box}")
