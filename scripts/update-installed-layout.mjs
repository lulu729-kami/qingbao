/** Update the embedded web UI while keeping the installed native backend and classic UI.
 * Usage: node scripts/update-installed-layout.mjs --original backup.exe --output candidate.exe
 * Run npm run build first. Uses the untouched pre-layout executable as input.
 * The legacy module keeps its exports and lazy chunks. Only its root mount is conditional.
 */
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
const args=process.argv.slice(2);const option=n=>args[args.indexOf(n)+1];
if(!args.includes('--original')||!args.includes('--output'))throw Error('Provide --original and --output');
const input=path.resolve(option('--original')),output=path.resolve(option('--output'));
if(input===output)throw Error('Write to a new executable; keep the original backup');
const src=fs.readFileSync(input);const pe=src.readUInt32LE(0x3c),n=src.readUInt16LE(pe+6),optional=pe+24;
if(src.readUInt16LE(optional)!==0x20b)throw Error('Expected PE32+');
const base=Number(src.readBigUInt64LE(optional+24));const fa=src.readUInt32LE(optional+36),sa=src.readUInt32LE(optional+32);
const headers=optional+src.readUInt16LE(pe+20);const sections=[];
for(let i=0;i<n;i++){const h=headers+40*i;sections.push({rva:src.readUInt32LE(h+12),size:src.readUInt32LE(h+8),raw:src.readUInt32LE(h+20),rawSize:src.readUInt32LE(h+16)});}
const offset=va=>{for(const s of sections)if(va>=base+s.rva&&va<base+s.rva+s.rawSize)return va-base-s.rva+s.raw;return -1;};
const refs={};
for(let i=0;i<src.length-32;i+=8){const len=Number(src.readBigUInt64LE(i+8));if(len<10||len>100)continue;const p=offset(Number(src.readBigUInt64LE(i)));if(p<0)continue;const name=src.subarray(p,p+len).toString();if(/^\/assets\/index-[\w-]+\.(js|css)$/.test(name)){
 const kind=name.endsWith('.js')?'js':'css';const data=offset(Number(src.readBigUInt64LE(i+16)));const size=Number(src.readBigUInt64LE(i+24));if(data<0||size<=0||data+size>src.length)continue;
 zlib.brotliDecompressSync(src.subarray(data,data+size));if(refs[kind])throw Error('Ambiguous asset table');refs[kind]={ref:i,name,data,size};}}
if(!refs.js||!refs.css)throw Error('Could not locate the installed asset table');
const align=(v,a)=>Math.ceil(v/a)*a;const raw=align(src.length,fa);const rva=align(Math.max(...sections.map(s=>s.rva+s.size)),sa);
if(headers+(n+1)*40>Math.min(...sections.map(s=>s.raw)))throw Error('No room for an additional section header');
const readOld=kind=>zlib.brotliDecompressSync(src.subarray(refs[kind].data,refs[kind].data+refs[kind].size)).toString('utf8');
const oldjs=readOld('js'),oldcss=readOld('css');
if(oldjs.includes('globalThis.__readerClassic'))throw Error('Use the untouched pre-layout backup as --original');
const dist=new URL('../dist/assets/',import.meta.url),files=fs.readdirSync(dist);
const js=fs.readFileSync(new URL(files.find(f=>f.endsWith('.js')),dist),'utf8');
const css=fs.readFileSync(new URL(files.find(f=>f.endsWith('.css')),dist),'utf8');
if(js.includes('get_bilibili_rank')&&!src.includes(Buffer.from('get_bilibili_rank'))){
 throw Error('Native backend does not contain get_bilibili_rank. Run npm run build:desktop; do not use the historical handoff/reader-base.exe for this UI.');
}
const marker='localStorage.getItem(`mudu-theme`)!==`light`&&document.documentElement.classList.add(`dark`),';
const start=oldjs.lastIndexOf(marker), end=oldjs.lastIndexOf('export{');
if(start<0||end<start)throw Error('Original mount boundary changed');
const old=oldjs.slice(0,start)+'if(globalThis.__readerClassic){'+oldjs.slice(start,end)+'}\n'+oldjs.slice(end);
const init="globalThis.__readerClassic=localStorage.getItem('mudu-classic-ui')==='1';document.documentElement.dataset.readerLayout=globalThis.__readerClassic?'classic':'hub';";
const setup="if(!localStorage.getItem('mudu-hub-initialized')){const k='mudu-overview-v1';try{const o=JSON.parse(localStorage.getItem(k)||'{}');o.version=1;o.mode='sidebar';localStorage.setItem(k,JSON.stringify(o))}catch{}localStorage.setItem('mudu-hub-initialized','1')}";
const toggle="if(globalThis.__readerClassic){const b=document.createElement('button');b.textContent='新版布局 →';Object.assign(b.style,{position:'fixed',bottom:'14px',right:'20px',zIndex:'999999',padding:'9px 16px',borderRadius:'8px',background:'#327768',color:'#fff',border:'1px solid #91b7aa',font:'12px Microsoft YaHei',cursor:'pointer'});b.onclick=()=>{localStorage.removeItem('mudu-classic-ui');location.reload()};document.body.append(b)}";
const alljs=init+old+'\nif(!globalThis.__readerClassic){'+setup+'\n(function(){'+js+'\n})();}\n'+toggle;
const tokens=':root[data-reader-layout=hub]{--foreground:#202923;--muted-foreground:#58635d;--prose:#303b34;--hub-summary:#424f47;--hub-accent:#276857;--hub-tint:#edf5f1;--hub-soft:#f7f8f8;--sidebar:#fafbfa;--background:#fff;--card:#fff}:root.dark[data-reader-layout=hub]{--foreground:#edf1ee;--muted-foreground:#b5c0b9;--prose:#e0e7e2;--hub-summary:#c7d0ca;--hub-accent:#9dd6bd;--hub-tint:#202f29;--hub-soft:#1c1e1d;--sidebar:#151716;--background:#191b1a;--card:#1c1e1d}';
const allcss=oldcss+tokens+'\n@scope (:root[data-reader-layout="hub"]) {\n'+css+'\n}';

const blobs={};for(const [kind,text] of [['js',alljs],['css',allcss]])blobs[kind]=zlib.brotliCompressSync(Buffer.from(text),{params:{[zlib.constants.BROTLI_PARAM_QUALITY]:11}});
const payload=Buffer.concat([blobs.js,blobs.css]);const out=Buffer.alloc(raw+align(payload.length,fa));src.copy(out);payload.copy(out,raw);
const h=headers+n*40;out.fill(0,h,h+40);out.write('.hub',h);out.writeUInt32LE(payload.length,h+8);out.writeUInt32LE(rva,h+12);out.writeUInt32LE(align(payload.length,fa),h+16);out.writeUInt32LE(raw,h+20);out.writeUInt32LE(0x40000040,h+36);
out.writeUInt16LE(n+1,pe+6);out.writeUInt32LE(align(rva+payload.length,sa),optional+56);out.writeUInt32LE(0,optional+64);
let cursor=0;for(const kind of ['js','css']){const ref=refs[kind].ref;out.writeBigUInt64LE(BigInt(base+rva+cursor),ref+16);out.writeBigUInt64LE(BigInt(blobs[kind].length),ref+24);cursor+=blobs[kind].length;}
fs.writeFileSync(output,out);console.log(JSON.stringify({input,output,section:'.hub',assets:refs,size:out.length},null,2));
