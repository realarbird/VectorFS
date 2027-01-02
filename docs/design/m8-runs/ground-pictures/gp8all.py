"""GP8 warm, the declared way: the first four pairs, the eight new ones, and all twelve together."""
import sys; sys.argv=["x"]
src=open("/tmp/claude-0/s/624733534552/scratchpad/flash/gp8.py").read().split("for name,p,k")[0]; exec(src)
def tell(name,pairs):
    a=[when(x) for x,_ in pairs]; b=[when(y) for _,y in pairs]; d=[y-x for x,y in zip(a,b)]; k=len(d); m=sum(d)/k; se=(sum((x-m)**2 for x in d)/(k-1)/k)**.5
    print(f"{name}: old {sum(a)/k:.2f} s, new {sum(b)/k:.2f} s, later by {' '.join(f'{x:+.2f}' for x in d)}; mean {m:+.2f} ± {se:.2f} s, middle {sorted(d)[k//2]:+.2f}")
one=[(f"gp7c-small-{i}-4k",f"gp7c-small-{i}-5k") for i in range(1,5)]; two=[(f"gp8-warm-{i}-4k",f"gp8-warm-{i}-5k") for i in range(5,13)]
tell("first four",one); tell("eight new",two); tell("all twelve",one+two)
