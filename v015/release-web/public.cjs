/* Only public, displayable fields cross this boundary. Used identically by the
   builder and by the page's local JSON importer. No wallet data is collected. */
(function(root) {
  'use strict';
  const key=s=>typeof s==='string' && /^[0-9a-f]{64}$/.test(s);
  const number=v=>Number.isSafeInteger(v)&&v>0?v:0;
  const stamp=v=>number(v)<=253402300799?number(v):0;
  const amount=v=>typeof v==='string' && /^[1-9]\d{0,15}$/.test(v) && BigInt(v)<=2100000000000000n;
  const text=(s,limit)=>typeof s==='string'?s.slice(0,limit).replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u202a-\u202e\u2066-\u2069]/g,''):'';
  const portrait=s=>typeof s==='string' && /^[\da-f]{1024}$/.test(s);
  // CIDv1, raw multicodec, SHA-256. Lowercase base32 with zero padding bits.
  const cid=s=>typeof s==='string'&&/^bafkrei[a-h][a-z2-7]{50}[aeimquy4]$/.test(s);
  const picture=m=>cid(m?.cid)&&cid(m?.thumb)&&number(m.width)&&number(m.height)&&
    Math.max(m.width,m.height)<=6000&&m.width*m.height<=24000000;
  const kinds=new Set(['post','reply','repost','reaction','profile','delete']);
  const fail=()=>{throw new Error('Invalid public ZecMail snapshot');};
  function clean(s) {
    if(!['testnet','mainnet','regtest'].includes(s?.network) || !Array.isArray(s.events) || s.events.length>150000) fail();
    const allowed=Array.isArray(s.chain_ids)?new Set(s.chain_ids):null;
    const pending=new Set(Array.isArray(s.chain_pending)?s.chain_pending:[]);
    const rows=[],byId=new Map(),hidden=new Set();
    for(const e of s.events) {
      if(!kinds.has(e?.kind) || !key(e.id) || !key(e.author) || (allowed&&!allowed.has(e.id)) ||
        pending.has(e.id) || e.pending || e.confirmed===false || (e.network && e.network!==s.network) || byId.has(e.id)) continue;
      const row={id:e.id,kind:e.kind,author:e.author,target:key(e.target)?e.target:'',
        created:stamp(e.created),seq:number(e.seq),text:''};
      if(number(e.height)) row.height=e.height;
      if(e.kind==='profile') row.profile={name:text(e.profile?.name,96),bio:text(e.profile?.bio,512)};
      if(['post','reply','repost'].includes(e.kind)) {
        row.text=text(e.text,24576);
        const count=Array.isArray(e.media)?e.media.length:number(e.attachments);
        if(count) row.attachments=Math.min(40,count);
        if(Array.isArray(e.media)&&count>0&&count<=9&&e.media.every(picture)){
          row.media=e.media.map(({cid,thumb,width,height})=>({cid,thumb,width,height}));
        }
      }
      rows.push(row);byId.set(row.id,row);
    }
    for(const e of rows) if(e.kind==='delete' && byId.get(e.target)?.author===e.author) hidden.add(e.target);
    const events=rows.filter(e=>e.kind!=='delete' && !hidden.has(e.id));
    const reg=s.zid?.registry||s.registry||{},assets={},primary={},trades=[];
    for(const a of Object.values(reg.assets||{})) {
      if(!key(a?.id) || !key(a.owner) || !portrait(a.pixels)) continue;
      const {id,owner,pixels}=a;
      const o=a.offer;
      const offer=key(o?.id)&&amount(o.price)?{id:o.id,price:o.price,atomic:o.atomic===true,lock:key(o.lock)?o.lock:'',
        deadline:number(o.deadline)}:null;
      assets[id]={id,owner,pixels,offer,height:number(a.height),minted:stamp(a.minted),transfers:number(a.transfers)};
    }
    for(const [owner,id] of Object.entries(reg.primary||{})) if(key(owner)&&key(id)&&assets[id]?.owner===owner) primary[owner]=id;
    if(Array.isArray(reg.trades)) for(const t of reg.trades) {
      if(!key(t?.id) || !key(t.asset) || !key(t.seller) || !key(t.buyer) || t.seller===t.buyer ||
        !amount(t.price) || !stamp(t.time) || t.pending || t.confirmed===false || (t.network && t.network!==s.network)) continue;
      const {id,asset,seller,buyer,price,time}=t;
      trades.push({id,asset,seller,buyer,price,time,height:number(t.height),atomic:t.atomic===true});
    }
    const when=typeof s.as_of==='string'?Date.parse(s.as_of):stamp(s.as_of)*1000;
    return {network:s.network,chain_tip:number(s.chain_tip),as_of:Number.isFinite(when)&&when>0?new Date(when).toISOString():'',
      events,zid:{registry:{assets,primary,trades}}};
  }
  if(typeof module==='object' && module.exports) module.exports=clean;
  else root.publicSnapshot=clean;
})(globalThis);
