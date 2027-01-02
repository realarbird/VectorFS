import sys; sys.path.insert(0,"/tmp/claude-0/s/624733534552/scratchpad/flash"); import gp7c
for name,r in (("first four",range(1,5)),("four new",range(5,9)),("all eight",range(1,9))): gp7c.show("small, "+name,"4k","5k",[(f"gp7c-small-{i}-4k",f"gp7c-small-{i}-5k") for i in r])
