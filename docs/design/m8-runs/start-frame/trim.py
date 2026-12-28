"""The kit's trim sheet as build_common_kit.py draws it, without Blender, put into a stand-in for the light tower."""
import sys,types,struct,zlib,json,io
from pathlib import Path
from unittest import mock
repo,src,dst=sys.argv[1:]
sys.dont_write_bytecode=True
class Any(mock.MagicMock): pass
bpy=types.ModuleType("bpy"); bpy.types=mock.MagicMock(); bpy.data=mock.MagicMock(); sys.modules["bpy"]=bpy
for m in ("mathutils","bmesh"): sys.modules[m]=mock.MagicMock()
sys.path.insert(0,repo+"/assets-src/airports/common")
import build_common_kit as k
got={}
def save(self,name,path): got["c"]=self; return mock.MagicMock()
k.PixelCanvas.save_to_blender_image=save
k.generate_common_trim_sheet_image(Path("/nonexistent"))
c=got["c"]; w,h,buf=c.width,c.height,bytes(c.buf)
def paeth(a,b,c):
    p=a+b-c;x,y,z=abs(p-a),abs(p-b),abs(p-c); return a if x<=y and x<=z else b if y<=z else c
out=bytearray(); prev=bytes(w*4)
for y in range(h):
    row=buf[y*w*4:(y+1)*w*4]; zero=bytes(4)+row[:-4]
    cand=[(0,row),(1,bytes((a-b)&255 for a,b in zip(row,zero))),(2,bytes((a-b)&255 for a,b in zip(row,prev)))]
    f,best=min(cand,key=lambda t:sum(min(v,256-v) for v in t[1])); out.append(f); out+=best; prev=row
ch=lambda t,d:struct.pack(">I",len(d))+t+d+struct.pack(">I",zlib.crc32(t+d))
png=b"\x89PNG\r\n\x1a\n"+ch(b"IHDR",struct.pack(">IIBBBBB",w,h,8,6,0,0,0))+ch(b"IDAT",zlib.compress(bytes(out),6))+ch(b"IEND",b"")
b=open(src,"rb").read(); n=struct.unpack("<I",b[12:16])[0]; j=json.loads(b[20:20+n]); m=struct.unpack("<I",b[20+n:24+n])[0]; bin_=b[28+n:28+n+m]
bin_+=b"\0"*(-len(bin_)%4); at=len(bin_); bin_+=png; bin_+=b"\0"*(-len(bin_)%4)
j["bufferViews"].append({"buffer":0,"byteOffset":at,"byteLength":len(png)}); j["buffers"][0]["byteLength"]=len(bin_)
j["images"]=[{"mimeType":"image/png","name":"common_trim_sheet","bufferView":len(j["bufferViews"])-1}]; j["textures"]=[{"source":0}]
j["materials"][0].setdefault("pbrMetallicRoughness",{})["baseColorTexture"]={"index":0}
t=json.dumps(j).encode(); t+=b" "*(-len(t)%4)
o=struct.pack("<II",len(t),0x4E4F534A)+t+struct.pack("<II",len(bin_),0x004E4942)+bin_
open(dst,"wb").write(b"glTF"+struct.pack("<II",2,12+len(o))+o); print(w,h,"png",len(png),"glb",12+len(o))
