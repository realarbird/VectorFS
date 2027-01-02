"""Plants one bug in the compressed pictures (docs/design/m8-ground-pictures.md, second commit). usage: plant-bc7.py N"""
import sys
I,B,G,R="crates/vfs-terrain/src/imagery.rs","crates/vfs-terrain/src/bc7.rs","crates/vfs-render/src/gpu.rs","crates/vfs-terrain/src/room.rs"
P=[
("the room doesn't follow what's in use",R,"(self.wanted as usize).clamp(*self.limits.start(), *self.limits.end())","*self.limits.start()"),
("the room falls at once",R,".max(self.wanted - FALLS * time)",".max(0.0 * time)"),
("a wrong row length",I,"side.div_ceil(4) * 16)","side.next_multiple_of(4) * 16)"),
("the ends are swapped and the order isn't",B,"        order = order.map(|i| 15 - i);\n","        order[0] = 15 - order[0];\n"),
("the ends are never swapped",B,"    if order[0] >= 8 {","    if order[0] >= 16 {"),
("the smallest copies' last row and column aren't repeated",B,"rgba[(y * side + x) * 4 + color].into()","rgba[if left * 4 + i % 4 < side && top * 4 + i / 4 < side { (y * side + x) * 4 + color } else { color }].into()"),
("the smaller copies stay plain",I,"            for (level, pixels) in levels.iter_mut().enumerate() {","            for (level, pixels) in levels.iter_mut().enumerate().take(1) {"),
("rows and columns of a block are swapped",B,"(left * 4 + i % 4).min(side - 1);\n                    let y = (top * 4 + i / 4).min(side - 1);","(left * 4 + i / 4).min(side - 1);\n                    let y = (top * 4 + i % 4).min(side - 1);"),
("alpha's lowest bits are 0",B,"put((1 << 16) - 1, 16);","put((1 << 14) - 1, 16);"),
("the device isn't asked for it",G," | wgpu::Features::TEXTURE_COMPRESSION_BC",""),
("read as plain light",I,"wgpu::TextureFormat::Bc7RgbaUnormSrgb","wgpu::TextureFormat::Bc7RgbaUnorm"),
("one color is not halved right",B,"first.map(|v| v / 2)]","first.map(|v| (v + 1) / 2)]"),
("the room comes down by the frame",R,"self.wanted - FALLS * time","self.wanted - FALLS / 60.0 + 0.0 * time"),
("a pause counts in full",R,"(now - self.last).min(LONGEST_FRAME)","(now - self.last)"),
("those in use aren't counted",I,"            self.used += 1;\n","            self.used += 0;\n"),
("three times in place of four",I,"const TIMES: f32 = 4.0;","const TIMES: f32 = 3.0;"),
("the second pass is never taken",B,"        if new_error < error {","        if new_error < 0 {"),
("the colors lie evenly, not as the format says",B,"((i32::from(64 * i + 7) * 4370) >> 16) as i16","4 * i"),
]
n=int(sys.argv[1]); name,p,a,b=P[n-1]; t=open(p).read()
assert t.count(a)==1,(t.count(a),a); open(p,"w").write(t.replace(a,b)); print(f"{n}. {name}:",end=" ",flush=True)
