import json,struct,sys
src,dst=sys.argv[1:]
b=open(src,'rb').read(); n=struct.unpack('<I',b[12:16])[0]; j=json.loads(b[20:20+n]); rest=b[20+n:]
names=[x.get('name') for x in j['nodes']]; print(names)
new=['beacon_head','common_beacon_tower_beacon_lens_a','common_beacon_tower_obstruction_light']
i=0
for node in j['nodes']:
    if node.get('name')=='windsock_swivel': node['name']='beacon_head'
for name in new[1:]: j['nodes'].append({'name':name}); 
j['scenes'][0]['nodes']+= [len(j['nodes'])-2,len(j['nodes'])-1]
t=json.dumps(j).encode(); t+=b' '*(-len(t)%4)
open(dst,'wb').write(b[:8]+struct.pack('<III',20+len(t)+len(rest),len(t),0x4E4F534A)+t+rest)
