"""GP6: the ground's dots before and after the compression, with the real pictures. usage: gp6.py CAPS
A dot counts as the ground's if it changed at all: fewer than there are, so the share is told too high rather than too low."""
import sys,glob,os
from PIL import Image,ImageChops
C=sys.argv[1]; worst=0
for a in sorted(glob.glob(C+"/gp6-before-*/*.png")):
    b=a.replace("gp6-before","gp6-after")
    if not os.path.exists(b): print("missing",b); continue
    x,y=Image.open(a).convert("RGB"),Image.open(b).convert("RGB"); r,g,bl=ImageChops.difference(x,y).split(); d=ImageChops.lighter(ImageChops.lighter(r,g),bl); h=d.histogram(); n=sum(h); c=n-h[0]; over=sum(h[13:]); m=sum(i*v for i,v in enumerate(h))/max(c,1)
    share=100*over/max(c,1); worst=max(worst,share)
    print(f"{a.split('gp6-before-')[1]:38} changed {100*c/n:5.1f}% of the picture, by {m:.2f} in the middle, most {max(i for i,v in enumerate(h) if v):3}; over 12: {over:6} dots, {share:.3f}% of the changed{'' if share<=0.1 else '  <-- over 0.1%'}")
print(f"the worst: {worst:.3f}%")
