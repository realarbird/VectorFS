//! How approach-through.txt was flown: this goes at the end of crates/vfs-sim/src/guided/slow_speed.rs in a
//! scratch checkout, and is run with `cargo test --release -p vfs-sim --lib scratch_approaches_through -- --nocapture`.
import json,glob
p='/root/.claude/projects/-home-user-VectorFS/908f320d-7f53-59fb-972d-2057c5c1fe00.jsonl'; code=None
for l in open(p):
    if 'fn scratch_through' not in l: continue
    d=json.loads(l)
    for c in (d.get('message',{}).get('content') or []):
        if isinstance(c,dict) and c.get('type')=='tool_use' and 'fn scratch_through' in c['input'].get('command',''):
            t=c['input']['command']; code=t[t.index("<<'E'\n")+6:t.index('\nE\n')]
assert code
head='''//! How approach-through.txt was flown: this goes at the end of crates/vfs-sim/src/guided/slow_speed.rs in a
//! scratch checkout, and is run with `cargo test --release -p vfs-sim --lib scratch_approaches_through -- --nocapture`.
'''
open('/home/user/VectorFS/docs/design/m8-runs/slow-with-spd-off/approach_through.rs','w').write(head+code.lstrip('\n')+'\n')
p='docs/design/m8-autopilot-slow-with-spd-off.md'; t=open(p).read()
def one(a,b):
    global t
    assert t.count(a)==1,(t.count(a),a); t=t.replace(a,b)
one("These flights are at 90 kt and more, and it's never at work in them. What the guard does on an approach at 65 kt is in SPD's gate 2a.",'''These flights are at 90 kt and more, and it's never at work in them. ~~What the guard does on an approach at 65 kt is in SPD's gate 2a.~~ **That was wrong** (found on 29 December). Gate 2a's approaches are law 2's to the bit, so the guard isn't at work in them either, and where one parts from law 2 the test ends. So these were flown, after the law was final:

**Approaches with the guard at work, 29 December. No gate asks for them, so they're told and not judged** (`approach-through.txt`, `approach_through.rs`). Full flaps at 65 kt, from 5 NM out to 200 ft over the runway, on laws 2 and 3.

| | Law 2 | Law 3 |
| --- | --- | --- |
| **SPD on,** in light turbulence, the flaps going out as it begins: both weights, four seeds | All 8 to 200 ft, slowest 55.8 kt, at most 0.12 dots off the slope | The same, to every digit printed. The guard works in 2 of the 8, for 2 and 3 s |
| **SPD off** once it's on the slope, with 0, 0.1 and 0.2 of the throttle, still air until then: both weights, one seed | **Lets go in all 6,** at 50 to 52 kt, some 1,200 ft up and 0.2 dots under the slope | **Stays on in all 6,** never under 56.2 kt, **but it sinks 5.6 to 6.5 dots under the slope.** It comes to 200 ft over the runway's height 2 to 3 NM short of it, and there it lets go as on any approach |

- **So with SPD off and too little power an approach ends another way on law 3.** Law 2 gives the airplane back slow and high. Law 3 keeps it flying and gives up the slope for it, all the way down.
- **The player sees LOW SPD.** The sign's own test closes the throttle on the slope, and it's lit 0.2 dots under it, 822 ft over the runway at 68 kt. The needle runs to its stop as well.
- **I haven't changed the law for this.** It does what the plan says: the airspeed comes before the climb or the slope. But the plan never named the slope, so the lead and Antigravity should know it before they approve.''')
open(p,'w').write(t)
