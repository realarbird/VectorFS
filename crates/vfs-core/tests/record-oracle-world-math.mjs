/** New Node fixtures only. Run on the same pinned arm64 Node used for the original goldens. */
import {writeFileSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
if(process.version!=='v26.7.0'||process.arch!=='arm64'||process.platform!=='darwin')throw new Error('requires Node v26.7.0 arm64 Darwin');
const view=new DataView(new ArrayBuffer(8));
const bits=x=>{view.setFloat64(0,x,false);return view.getBigUint64(0,false).toString(16).padStart(16,'0')};
const value=h=>{view.setBigUint64(0,BigInt('0x'+h),false);return view.getFloat64(0,false)};
const vectors=[];
const add=(op,x,y)=>vectors.push({op,input:y===undefined?[bits(x)]:[bits(x),bits(y)],output:bits(y===undefined?Math[op](x):Math.pow(x,y))});
for(let i=0;i<=2048;i++){
 const lat=-1.4844222297453324+2*1.4844222297453324*i/2048;
 add('tan',lat);add('asinh',Math.tan(lat));add('sinh',Math.PI*(1-2*i/2048));add('pow',.1+2*i/2048,1.5);
}
const boundaries=['0000000000000000','0000000000000001','000fffffffffffff','0010000000000000','3c90000000000000','3e20000000000000','3e30000000000000','3fe5942800000000','3fe921fb54442d18','3ff0000000000000','3ff921fb54442d18','4000000000000000','4036000000000000','41b0000000000000','40862e4200000000','408633ce8fb9f87d','7fefffffffffffff','7ff0000000000000','7ff8000000000001'];
for(const h of boundaries){
 const u=BigInt('0x'+h);
 for(const d of [-2n,-1n,0n,1n,2n]){
  if(u+d<0n||u+d>0x7fffffffffffffffn)continue;
  const x=value((u+d).toString(16).padStart(16,'0'));
  for(const signed of [x,-x])for(const op of ['tan','asinh','sinh'])add(op,signed);
 }
}
let random=0x12345678;
const unit=()=>{random^=random<<13;random^=random>>>17;random^=random<<5;return (random>>>0)/4294967296};
for(let i=0;i<1024;i++){
 add('tan',(unit()*2-1)*Math.PI*1000);
 add('asinh',(unit()*2-1)*16);
 add('sinh',(unit()*2-1)*22);
}
for(const x of [0,-0,Number.MIN_VALUE,-Number.MIN_VALUE,1,-1,2,-2,1e-300,-1e-300,1e300,-1e300,Number.MAX_VALUE,-Number.MAX_VALUE,Infinity,-Infinity,NaN]){
 for(const y of [0,-0,1,-1,2,-2,.5,-.5,1.5,3,Infinity,-Infinity,NaN,2**20,2**20+1])add('pow',x,y);
}
const powPlatformDifferences=[
 {input:['3fe3eb3333333333','3ff8000000000000'],node:'3fdf6e26400d1dff',portable:'3fdf6e26400d1e00'},
 {input:['3ff461999999999a','3ff8000000000000'],node:'3ff700cab1d4daad',portable:'3ff700cab1d4daae'},
 {input:['3ff5f9999999999a','3ff8000000000000'],node:'3ff9c0da01d7d9cf',portable:'3ff9c0da01d7d9d0'},
 {input:['3ff819999999999a','3ff8000000000000'],node:'3ffd93e961cf77b5',portable:'3ffd93e961cf77b6'},
];
const fixture={schemaVersion:1,oracle:{node:process.version,v8:process.versions.v8,arch:process.arch,platform:process.platform},powPolicy:{decision:'Keep portable correctly rounded DD pow; no host powf or input-specific patches. Frozen tolerances do not change.',source:'https://github.com/nodejs/node/blob/v26.7.0/deps/v8/src/numbers/ieee754.cc#L11-L45',portableReference:'Python decimal precision 120, Decimal.from_float(x) ** Decimal(1.5), rounded to binary64',platformDifferences:powPlatformDifferences},vectors};
writeFileSync(fileURLToPath(new URL('./oracle-world-math.json',import.meta.url)),JSON.stringify(fixture)+'\n');
console.log(JSON.stringify({vectors:vectors.length,operations:Object.fromEntries(['tan','asinh','sinh','pow'].map(op=>[op,vectors.filter(v=>v.op===op).length]))}));
