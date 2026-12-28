/* Orthographic procedural RandomX illustration. Static copper is pre-rendered.
   Sensor values steer movement and event accents, never invented register,
   nonce or digest values. The geometry intentionally runs in slow motion. */
window.MiningVisual=(()=>{
 'use strict';
 const TAU=2*Math.PI, sin=Math.sin,cos=Math.cos;
 const amber='#ff992e',bright='#ffe7ad',ice='#74defe',green='#50ffc1',red='#ff654b';
 const colors={amber,bright,ice,green,red};
 const clamp=(n,min,max)=>Math.max(min,Math.min(max,n));
 function randomSequence(seed=12){
   return ()=> (seed=(Math.imul(seed,1664525)+1013904223)>>>0)/4294967296;
 }
 function sheet(w,h){
   const canvas=document.createElement('canvas');canvas.width=w;canvas.height=h;
   return canvas;
 }
 function stroke(g,c,w=1){g.lineWidth=w;g.strokeStyle=c;g.stroke();}
 function poly(g,pts,c,w=1,fill){
   g.beginPath();for(const p of pts)g.lineTo(...p);
   if(fill){g.closePath();g.fillStyle=fill;g.fill();}
   if(c)stroke(g,c,w);
 }
 function grad(g,x,y,u,v,...c){
   const a=g.createLinearGradient(x,y,u,v);c.forEach((b,i)=>a.addColorStop(i/(c.length-1),b));return a;
 }
 function arc(g,x,y,rx,ry,color,width=1,start=0,end=TAU,angle=0){
   g.beginPath();g.ellipse(x,y,rx,ry,angle,start,end);stroke(g,color,width);
 }
 function sparks(){
   const map={};
   for(const [key,c] of Object.entries(colors)){
     const img=sheet(144,144),g=img.getContext('2d'),rad=g.createRadialGradient(72,72,0,72,72,72);
     for(const [f,a] of [[0,'ff'],[.095,'b9'],[.25,'60'],[.58,'1b'],[1,'00']])rad.addColorStop(f,c+a);
     g.fillStyle=rad;g.fillRect(0,0,144,144);map[key]=img;
   }
   return map;
 }
 const lights=sparks();
 function glow(g,x,y,w,h,alpha=1,c='amber'){
   const old=g.globalAlpha,mode=g.globalCompositeOperation;
   g.globalAlpha*=clamp(alpha,0,1);g.globalCompositeOperation='lighter';
   g.drawImage(lights[c],x-w,y-h,w*2,h*2);
   g.globalAlpha=old;g.globalCompositeOperation=mode;
 }
 function flare(g,x,y,r,c='amber'){
   glow(g,x,y,r,r,.95,c);glow(g,x,y,r*2.2,1+r*.13,.95,c);
   g.fillStyle='#fffbe1';g.fillRect(x-r*.12,y-r*.09,r*.24,r*.18);
 }
 function alpha(g,n,fn){g.save();g.globalAlpha*=clamp(n,0,1);fn();g.restore();}
 function at(g,x,y,fn){g.save();g.translate(x,y);fn();g.restore();}
 function text(g,msg,x,y,size,color){
   g.fillStyle=color;g.textAlign='center';g.textBaseline='middle';g.font='bold '+size+'px "JetBrains Mono", monospace';g.fillText(msg,x,y);
 }
 // Engraved circuitry on a CPU package, used as a projected material.
 function die(){
   const img=sheet(512,512),g=img.getContext('2d'),rnd=randomSequence(123);
   const gold=grad(g,0,0,512,476,'#fff0a5','#be6722','#fde089','#713708','#ffcf65','#fff8bd');
   g.fillStyle=gold;g.fillRect(0,0,512,512);
   g.fillStyle='#1b110e';g.fillRect(6,6,500,500);
   g.translate(256,256);
   for(let i=0;i<4;i++){
     g.rotate(Math.PI/2);
     for(let j=-233;j<=233;j+=9){
       g.fillStyle=j%3?'#f5a44a':'#fff69a';g.fillRect(j,-246,4,11);
       const dx=j*.53, y=-138-rnd()*45;
       poly(g,[[j,-233],[j,y-50],[dx,y+12],[dx,-122]],j%4?'#935321':'#ffd276',2);
     }
     for(let j=0;j<5;j++){
       g.save();g.translate(-180+j*90,-185);
       g.fillStyle='#20191a';g.fillRect(-37,-34,74,68);g.strokeStyle=gold;g.lineWidth=2;g.strokeRect(-37,-34,74,68);
       for(let k=-29;k<31;k+=7){g.fillStyle=rnd()<.25?'#ffdd8e':'#a35a19';g.fillRect(k,-27,4,54);}
       g.restore();
     }
   }
   for(const [r,col] of [[135,gold],[129,'#1b110e'],[118,gold],[114,'#361805'],[104,'#181011']]){
     g.fillStyle=col;g.fillRect(-r,-r,r*2,r*2);
   }
   g.lineWidth=7;g.strokeStyle=gold;g.strokeRect(-89,-89,178,178);
   // Engraved Z on the lid. It is not miner output.
   poly(g,[[-57,-44],[54,-44],[-53,44],[55,44]],'#ffe293',18);
   poly(g,[[-57,-44],[0,3],[54,-44]],'#ffe293',10);
   return img;
 }
 function circuit(g,j,side){
   const edge=j*256+128;
   const slope=side*3.15;
   const k=j===1?1.3:1;
   g.beginPath();g.moveTo(edge,side*10*k);
   g.bezierCurveTo(edge+123,side*11,edge+62,slope,edge+136,slope);
   g.bezierCurveTo(edge+204,slope,edge+176,side*10,edge+256,side*9);
 }
 function ground(g,w,h){
   const rnd=randomSequence(682);
   g.fillStyle=grad(g,0,-h/2,0,h/2,'#090b0f','#160f0a','#0e0d0f','#0b0e11');g.fillRect(0,-h/2,w,h);
   // A perspective coordinate grid with a faint reflected horizon.
   for(let y=19;y<h/2+24;y+=4+y*.13)poly(g,[[0,y],[w,y]],'#b17d410f',1);
   for(let x=-2300;x<3500;x+=87)poly(g,[[640+(x-640)*.22,8],[x,h/2+5]],'#d4924421',.7);
   for(let i=0;i<410;i++){
     const x=rnd()*w,y=(rnd()-.5)*h,s=rnd()*1.5+.2;
     g.fillStyle=rnd()>.45?'#eb913954':'#ecbb8255';g.fillRect(x,y,s,s);
   }
   for(let i=0;i<5;i++){
     const x=128+i*256,r=i===2?132:86;
     glow(g,x,4,r*1.7,r*1.32,.36);
     for(let j=0;j<3;j++)arc(g,x,r*.79,r*(.95+j*.13),r*(.15+j*.037),'#df8f3a38',.75);
     glow(g,x,r*.79,r*.93,9,.34);
     for(const direction of [-1,1]){
       const x1=x+direction*94;
       poly(g,[[x1,-70],[x1,-88],[x1-direction*18,-88]],'#d5833d4c',.9);
       poly(g,[[x1,62],[x1,80],[x1-direction*18,80]],'#d5833d4c',.9);
     }
   }
   for(let i=0;i<4;i++)for(let j=-6;j<=6;j++){
     circuit(g,i,j);stroke(g,'#d864100c',7);stroke(g,Math.abs(j)%2?'#9d581f':'#f19e46a9',j%3===0?1.55:.75);
   }
   for(const x of [0,1150])for(let i=-4;i<=4;i++){
     const y=i*11;
     poly(g,[[x,y*.5],[x+34,y*.5],[x+50,y],[x+130,y]],'#ffa14350',1);
     if(i%2===0)flare(g,x+34,y*.5,3.4);
   }
   for(const x of [256,512,768,1024]){
     glow(g,x,0,73,36,.43);
     for(let j=-7;j<=7;j++)g.fillRect(x,j*5,1,1);
   }
 }
 // 01 | Separate input, nonce and seed planes. A new job sends an azure scan.
 function input(g,t,job){
   const gold=grad(g,-60,-60,75,58,'#fbe3a0','#eb932e','#7c380a','#ffbd57','#fff6d4');
   for(let k=3;k>=0;k--){
     const x=-k*(13+job*4)+18, y=-k*6+11+sin(t*1.9-k*.7)*3;
     g.save();g.transform(.88,-.36,0,1,x,y);
     const edge=job>0.14?ice:gold;
     poly(g,[[-48,-52],[-42,-58],[31,-58],[48,-41],[48,52],[42,58],[-43,58],[-48,53]],edge,k===0?2:1.3,
       grad(g,-46,-60,40,58,'#4c2913','#141318','#1b1010','#452512'));
     g.beginPath();
     for(let l=-41;l<=42;l+=7){g.moveTo(-46,l);g.lineTo(-40,l);}
     stroke(g,bright);
     if(!k){
       for(let m=0;m<7;m++){
         const yy=-39+m*7;
         for(let j=0;j<9;j++){
           g.fillStyle=(Math.floor(t*4)+j+3*m)%5===0?'#ffdd94':(j%3===0?'#a75e29':'#ffc15f96');
           g.fillRect(-32+j*7.7,yy,5,3.7);
         }
       }
       const scan= -39+((t*.8)%1)*42;
       glow(g,0,scan,61,6,.72,job?'ice':'amber');
       g.fillStyle=job?ice:bright;g.fillRect(-32,scan,65,1.5);
       g.fillStyle='#120c09';g.fillRect(-35,16,71,24);
       g.strokeStyle='#f6a444';g.lineWidth=1;g.strokeRect(-35,16,71,24);
       text(g,'NONCE',0,29,15,job?ice:bright);
       flare(g,42,55,10);
     }
     g.restore();
   }
   if(job>0)glow(g,0,0,140,124,.55*job,'ice');
 }
 // 02 | Floating orthographic stack. Reuse a seed's dataset between jobs.
 function memory(g,t,loading,hit){
   const a=.75+.15*sin(t*.72),c=cos(a),s=sin(a);
   for(let k=0;k<5;k++){
     const d=loading?6*(1+sin(t*3)):hit*7;
     const y=(2-k)*(20+d)+sin(t*2+k*.5)*2;
     const pulse=.5+.5*cos(k*1.27+t*4);
     g.save();g.transform(c,.48*s,-s,.48*c,0,y);
     const ink=(loading||hit>.35)?ice:'#ffbe54';
     for(const j of [6,0]){
       g.save();g.translate(j*s,j*c);
       g.fillStyle=j?'#733006':grad(g,-50,-50,50,50,'#75400c','#1b1814','#5e2a08');
       g.fillRect(-51,-51,102,102);
       g.strokeStyle=j?'#cd6b25':ink;g.lineWidth=2;g.strokeRect(-51,-51,102,102);
       g.restore();
     }
     if(k===4)for(let i=-4;i<=4;i++)for(let j=-4;j<=4;j++){
       g.fillStyle=[ink,'#984204','#f78819','#ffd569','#5d2d09'][(Math.abs(i*i+j*3+Math.floor(t*4)))%5];
       g.fillRect(i*10-4,j*10-4,8,8);
     }
     g.lineWidth=3;g.setLineDash([3,4]);g.lineDashOffset=t*15;
     g.strokeStyle=bright;g.strokeRect(-46,-46,92,92);
     g.restore();
     glow(g,0,y+33,90,12,pulse*.6,loading?'ice':'amber');
     flare(g,51*(c-s),y+.48*51*(s+c),7+4*pulse);
   }
 }
 // 03 | CPU package. Project each plane with the same rotation and depth.
 // Pins on a face never overlap. Stroke each finish in one pass.
 const pins=[[],[]];
 for(let i=0;i<27;i++)pins[i%5===2?1:0].push((i+.4)/27);
 function core(g,t,material,heat,enabled,which){
   const a=.77+.29*sin(t*.53),c=cos(a),s=sin(a),tilt=.43+.05*cos(t*.48);
   const p=(u,v,h)=>[u*c-v*s,(u*s+v*c)*tilt+h];
   const rad=74;
   const inset=enabled?sin(t*1.7)*4+3*sin(t*1.32*TAU):0;
   const corners=h=>[p(-rad,-rad,h),p(rad,-rad,h),p(rad,rad,h),p(-rad,rad,h)];
   const copper=grad(g,-115,0,115,0,'#ff9a33','#64320b','#ffcd6e','#fff2ae','#a55c18','#e68b23','#ffdc99');
   for(let i=0;i<3;i++){
     const k=t*(i===1?-.64:.42)+i*2.5;
     arc(g,0,9,137-i*6,65-i*5,'#99532688',1,k,k+4.8);
     arc(g,0,9,137-i*6,65-i*5,'#ffd482',2,k,k+.53);
     flare(g,(137-i*6)*cos(k),9+(65-i*5)*sin(k),7);
   }
   function plate(h,depth,top){
     const bottom=corners(h+depth),surface=corners(h);
     const edge=grad(g,0,h,0,h+depth+26,'#683411','#321806','#0c0c0e');
     for(const q of [1,2]){
       const b=surface[q],d=surface[q+1];
       poly(g,[b,d,bottom[q+1],bottom[q]],'#eb953d',1.15,edge);
       for(let finish=0;finish<pins.length;finish++){
         g.beginPath();
         for(const u of pins[finish]){
           const x=b[0]+(d[0]-b[0])*u,y=b[1]+(d[1]-b[1])*u+1;
           g.moveTo(x,y);g.lineTo(x,y+depth-2);
         }
         stroke(g,finish?'#ffedb2':copper,1.8);
       }
     }
     poly(g,surface,copper,2,top);
   }
   plate(40,11,'#361d0c');plate(25,6,'#462310');
   const roof=-34+inset;
   const e=heat+.18;
   if(enabled){
     for(let i=-4;i<=4;i++){
       const x=i*13,y=22-Math.abs(i)*3;
       const h=y-roof-8;
       g.fillStyle=grad(g,0,y-h,0,y,'#f5931300','#ff9a3459','#fff7a4c9');
       g.fillRect(x-1.2,y-h,2.4,h);
     }
     glow(g,0,9,139,85,.65*e);
   }
   plate(3,6,'#5e2d09');
   // The eight arcs mark the eight VM programs, not measured cycle progress.
   for(let i=0;i<8;i++){
     const a=TAU*i/8-.25;
     arc(g,0,5,116,53,enabled&&i===which?'#fff1ac':'#ffad4477',i===which?3:1.1,a,a+.58);
   }
   glow(g,0,36,111,27,.19+e*.42);
   plate(roof,12,'#17100b');
   g.save();g.transform(c,tilt*s,-s,tilt*c,0,roof);
   g.drawImage(material,-rad,-rad,rad*2,rad*2);
   g.strokeStyle=bright;g.lineWidth=2;g.strokeRect(-rad,-rad,2*rad,2*rad);
   if(enabled){
     glow(g,0,0,76,83,.35+heat*.3);
     const pos=(t*56)%230-115;
     const mask=grad(g,pos-33,0,pos+33,0,'#ffffff00','#fff8aa77','#ffffff00');
     g.fillStyle=mask;g.fillRect(-rad,-rad,2*rad,2*rad);
   }
   g.restore();
   for(const [x,y] of corners(roof))flare(g,x,y,enabled?12:6);
   if(enabled){
     glow(g,0,roof+32,149,24,.40+.16*sin(t*2.4));
     // Sequential light across the exposed layer between the die and its substrate.
     const u=(t*1.32)%1;
     const [x,y]=p(rad*(u<.5?u*4-1:1),rad*(u<.5?1:3-4*u),roof+19);
     flare(g,x,y,12,'ice');
   }
 }

 // 04 | Two inputs converge on a faceted commitment inside an orbital cage.
 function fuse(g,t,active){
   const a=t*1.9;
   for(let i=0;i<3;i++){
     const b=i*1.05+.5*sin(t*.63);
     arc(g,0,0,89,32,'#ef893f78',1,0,TAU,b);
     for(let j=0;j<2;j++){
       const p=(a*(i%2?1:-1))+j*Math.PI+i;
       arc(g,0,0,89,32,i===1?'#73c5d5':'#ffb54b',1.8,p-.8,p,b);
       const x=cos(p)*89,y=sin(p)*32;
       flare(g,x*cos(b)-y*sin(b),y*cos(b)+x*sin(b),active?10:5,i===1?'ice':'amber');
     }
   }
   const rim=grad(g,-52,-52,30,52,'#ffeeb1','#c26812','#ffba54','#853601','#fff9b7');
   for(let i=0;i<6;i++){
     const b=i*TAU/6+t*.53;
     arc(g,0,0,58,58,rim,3.7,b,b+.83);
     arc(g,0,0,64,64,'#f99732',.75,b+.33,b+1.18);
   }
   const points=[];
   for(let j=0;j<4;j++){
     const b=a*.49+j*Math.PI/2;
     points.push([cos(b)*41,sin(b)*19]);
   }
   for(const sign of [1,-1]){
     const p=[0,sign*46];
     for(let i=0;i<4;i++){
       const s=points[i],r=points[(i+1)%4];
       if(s[1]+r[1]<0)continue;
       poly(g,[p,s,r],bright,1.25,grad(g,0,sign*45,s[0],s[1],sign<0?'#fff6b7':'#793505','#d56f0f','#451700'));
     }
   }
   glow(g,0,0,66,69,active ? .83 : .25);
   if(active)flare(g,0,0,17+sin(t*3)*4);
 }
 // 05 | Target scanner. Only the miner's response triggers a check or X.
 // Cache geometry in diagram coordinates so scaling and highlight colors
 // stay live. All cells in a row light up together as the scanner passes.
 function dialGeometry(){
   const rim=new Path2D(),major=new Path2D(),minor=new Path2D(),rows=[];
   function hexagon(path,x,y,r){
     path.moveTo(x+cos(Math.PI/6)*r,y+r*.5);
     for(let i=1;i<6;i++){
       const a=Math.PI/6+i*TAU/6;
       path.lineTo(x+cos(a)*r,y+sin(a)*r);
     }
     path.closePath();
   }
   hexagon(rim,0,0,80);
   for(let j=-4;j<=4;j++){
     const row=new Path2D(),y=j*13.5;
     for(let i=-4;i<=4;i++){
       const x=(i+(j&1)*.5)*15.6;
       if(x*x+y*y<=3680)hexagon(row,x,y,8.3);
     }
     rows.push({row,y});
   }
   for(let i=0;i<60;i++){
     const a=i*TAU/60,r=i%5===0?81:87,tick=i%5===0?major:minor;
     tick.moveTo(cos(a)*r,sin(a)*r);tick.lineTo(cos(a)*91,sin(a)*91);
   }
   return {rim,major,minor,rows};
 }
 const dial=dialGeometry();
 function target(g,t,result,age,amount){
   const win=result==='accepted',tint=win?'green':'red';
   const mix=result?clamp((2.5-age)*2,0,1):0,ink=mix?colors[tint]:amber;
   g.fillStyle='#120f0c';g.fill(dial.rim);
   g.lineWidth=1.4;g.strokeStyle=ink;g.stroke(dial.rim);
   const scan=48*sin(t*1.68);
   g.lineWidth=.68;g.strokeStyle=ink+'56';
   for(const {row,y} of dial.rows){
     g.fillStyle=ink+(Math.abs(y-scan)<12?'52':'13');g.fill(row);g.stroke(row);
   }
   g.lineWidth=2;g.strokeStyle=bright;g.stroke(dial.major);
   g.lineWidth=1;g.strokeStyle=ink+'a9';g.stroke(dial.minor);
   for(let i=0;i<4;i++){
     const a=i*TAU/4-t*.58;
     arc(g,0,0,97,97,ink,2.4,a,a+.89);
     arc(g,0,0,100,100,ink+'70',1,a-.3,a+1.1);
     const b=-i*TAU/4+t*.94;
     arc(g,0,0,54,54,ink,3,b,b+.59);
     flare(g,54*cos(b),54*sin(b),7,mix?tint:'amber');
   }
   if(!mix){
     const b=t*1.68;
     for(let j=1;j<17;j++){
       const a=b-j*.042;
       poly(g,[[0,0],[cos(a)*61,sin(a)*61],[cos(a+.042)*61,sin(a+.042)*61]],null,0,'rgba(255,170,52,'+(.39-j*.022)+')');
     }
     poly(g,[[0,0],[61*cos(b),61*sin(b)]],bright,1.6);
     for(let i=0;i<4;i++){
       const x=cos(i*TAU/4),y=sin(i*TAU/4);
       poly(g,[[x*12,y*12],[x*24,y*24]],bright,1.4);
     }
     flare(g,0,0,12);return;
   }
   alpha(g,mix,()=>{
     glow(g,0,0,125,125,.85,tint);
     for(let i=0;i<3;i++){
       const p=clamp((age-i*.21)/1.3,0,1);
       if(!p||p===1)continue;
       const r=39+92*(1-(1-p)**2);
       alpha(g,1-p,()=>arc(g,0,0,r,r,ink,2.8));
     }
     for(let j=0;j<45;j++){
       const b=j*2.399,p=(age*(.68+j%9*.03)+j/45)%1,r=59+p*91;
       alpha(g,1-p,()=>poly(g,[[cos(b)*r,sin(b)*r],[cos(b)*(r+8),sin(b)*(r+8)]],j%3?ink:bright,1.6));
     }
     g.beginPath();g.arc(0,0,41,0,TAU);g.fillStyle=win?'#0c382d':'#400e0b';g.fill();stroke(g,ink,3);
     g.lineJoin='round';g.lineCap='round';
     if(win)poly(g,[[-20,0],[-6,14],[21,-14]],green,7);
     else for(const d of [-1,1])poly(g,[[d*15,-15],[-d*15,15]],red,7);
     if(amount>1)text(g,'×'+amount,0,117,14,ink);
   });
 }
 // Flow is illustrative, scaled to the measured rate. No one-dot-per-hash claim.
 function transfer(g,t,n,job,burst,reply,age){
   g.save();g.globalCompositeOperation='lighter';
   for(let j=0;j<4;j++){
     for(let k=0;k<n;k++){
       const side=[0,-3,3,5,-5,2,-2,6,-6,1,-1,4,-4][k];
       circuit(g,j,side);
       g.lineDashOffset=-(t*(84+(k%3)*27)+k*137+j*35);
       g.setLineDash([3,2,14,70+k*3]);stroke(g,k%3?'#f89c358a':'#ffe6aeee',k%3?1.3:1.85);
     }
     g.setLineDash([]);
     for(let k=0;k<Math.ceil(n/2);k++){
       const p=(t*(.45+.11*(k%4))+k*.187+j*.35)%1;
       const x=128+j*256+256*p, y=((k*5)%9-4)*(3.15+5.9*Math.abs(2*p-1)**1.6);
       g.fillStyle=grad(g,x-66,y,x,y,'#ffa53300','#faad3a69','#ffe499e8');g.fillRect(x-66,y,66,.95);
       flare(g,x,y,4+3*(k%2)+burst*3);
     }
   }
   g.restore();
   function wave(x,c){
     glow(g,x,0,117,113,.64,c);
     glow(g,x,0,264,8,.95,c);
     for(let i=-5;i<=5;i++)flare(g,x-cos(i*.37)*28,i*6,8,c);
   }
   if(job<2)wave(-90+job*765,'ice');
   if(reply&&age<1.65)alpha(g,1-age/1.65,()=>wave(1160-630*age,reply==='accepted'?'green':'red'));
 }
 // A two-way path links the VM and the scratchpad. The upper read bus
 // and lower write bus are diagrams, not sampled memory addresses.
 function loop(g,t,selected){
   for(const sign of [-1,1]){
     const back=sign>0,ink=back?amber:ice;
     function point(u){
       const p=back?1-u:u;
       return [388+245*p,sign*(46+56*4*p*(1-p))];
     }
     const trail=Array.from({length:29},(_,i)=>point(i/28));
     poly(g,trail,ink+(selected?'af':'4a'),1);
     const pace=(t*.92+(back ? .51 : 0))%1;
     for(let j=0;j<8;j++){
       const a=Math.max(0,pace-j*.021),b=Math.max(0,a-.021);
       alpha(g,(1-j/8)*.9,()=>poly(g,[point(a),point(b)],ink,2));
     }
     const p=point(pace);
     flare(g,p[0],p[1],selected?12:7,back?'amber':'ice');
     const [x,y]=point(.5),d=back?-1:1;
     for(const q of [-1,1]){
       const a=x+q*11;
       poly(g,[[a-d*4,y-4],[a+d*1,y],[a-d*4,y+4]],ink,1.5);
     }
     if(selected)text(g,back?'WRITE':'READ',x,y+sign*14,11,ink);
   }
 }
 // Mark the 8 successive VM programs only when a rate sample is current.
 // The active marker is a slowed-down illustration, never a cycle counter.
 function programBand(g,which,y){
   text(g,'VM',533,y,12,bright);
   for(let j=0;j<8;j++){
     const x=559+j*26,here=j===which;
     g.fillStyle=here?'#fbb055':'#251c15';g.fillRect(x-11,y-9,22,18);
     g.strokeStyle=here?bright:'#896339';g.lineWidth=1;g.strokeRect(x-11,y-9,22,18);
     if(here)glow(g,x,y,33,21,.43);
     text(g,'0'+(j+1),x,y+.5,11,here?'#191009':'#c79760');
   }
 }
 // A selected mechanism gets a second, slower explanatory trace inside
 // the canvas. Only algorithm names and constants are shown, no fake hashes.
 const traces=[
   ['JOB BLOB','NONCE [108..111]','BLAKE2b','SEED'],
   ['AES','2 MiB / THREAD','LOAD','STORE'],
   ['8 PROGRAMS','384 INSTRUCTIONS','2,048 LOOPS','MIX'],
   ['RX HASH','BLOB ∥ HASH','BLAKE2b-256','COMMITMENT'],
   ['COMMITMENT','SHARE TARGET','IF MET · SUBMIT','POOL REPLY']
 ];
 function anatomy(g,t,y,index,active){
   const parts=traces[index],pos=t*.84%4;
   for(let j=0;j<4;j++){
     const x=325+210*j,hot=active&&Math.floor(pos)===j;
     if(j!==0)text(g,'→',x-105,y,16,'#a46838');
     if(hot)glow(g,x,y,130,23,.4,'ice');
     text(g,parts[j],x,y,14,hot?ice:bright);
     poly(g,[[x-83,y+13],[x+83,y+13]],'#7a5630',1.25);
     if(hot){
       const to=x-83+166*(pos%1);
       poly(g,[[x-83,y+13],[to,y+13]],ice,1.75);
       flare(g,to,y+13,6,'ice');
     }
   }
 }
 function attach(canvas){
   const g=canvas.getContext('2d',{alpha:false}),mat=die(),base=sheet(1,1);
   let options={},seen=true,closed=false,raf=0,last=null,due=0,clock=0,travel=0,build=0,velocity=1;
   let pulses={},reply=null,amount=0,scale=1;
   const age=name=>clock-(pulses[name]??-100);
   const kick=name=>clamp(1-age(name)/1.55,0,1);
   const hashing=()=>options.phase==='mining'&&options.rate>0;
   const preparing=()=>options.phase==='initializing';
   function paint(){
     const ratio=Math.min(options.android?1.2:1.6,window.devicePixelRatio||1);
     const w=Math.round(canvas.clientWidth*ratio),h=Math.round(canvas.clientHeight*ratio);
     if(!w||!h)return;
     if(canvas.width!==w||canvas.height!==h||base.width!==w||base.height!==h){
       canvas.width=base.width=w;canvas.height=base.height=h;
       scale=w/1280;
       const b=base.getContext('2d');b.setTransform(scale,0,0,scale,0,h*.51);
       ground(b,1280,h/scale+18);
     }
     g.setTransform(1,0,0,1,0,0);g.drawImage(base,0,0);
     g.setTransform(scale,0,0,scale,0,h*.51);
     const active=hashing(),loading=preparing(),a=age(reply);
     const diagramHeight=h/scale,readable=canvas.clientWidth>=800;
     const which=active?Math.floor(travel*1.32)%8:-1;
     const inspecting=options.focus!=null;
     const mode=options.focus===1||options.focus===2;
     const share=reply&&a<2.5?reply:null;
     const lanes=clamp(Math.ceil(12*(options.threads||1)/(options.capacity||1)),1,12);
     const heat=active?clamp(velocity*.48+kick('speed')*.4,0,1):0;
     if(active){
       transfer(g,travel,1+lanes,age('job'),kick('speed'),share,a);
       loop(g,travel,mode);
     }
     // Keep the program indicator clear of the top-left status stamp.
     if(readable&&diagramHeight>=263)programBand(g,which,-Math.min(146,diagramHeight*.51-19));
     const nodes=[
       ()=>input(g,travel,kick('job')),
       ()=>memory(g,travel+build,loading,kick('dataset_ready')),
       ()=>core(g,travel,mat,heat,active,which),
       ()=>fuse(g,travel,active),
       ()=>target(g,travel,share,a,amount)
     ];
     nodes.forEach((paintNode,i)=>at(g,128+256*i,0,()=>{
       const focus=options.focus===i;
       if(focus){
         glow(g,0,0,172,121,.38,'ice');
         for(const d of [-1,1])for(const sign of [-1,1]){
           poly(g,[[d*98,sign*105],[d*116,sign*105],[d*116,sign*88]],ice,1.55);
         }
         g.scale(1.085,1.085);
       }
       const lit=active||loading&&i===1||i===4&&share||focus;
       alpha(g,lit?1:.56,paintNode);
     }));
     if(inspecting&&readable&&diagramHeight>=317){
       anatomy(g,travel,Math.min(202,diagramHeight*.49-26),options.focus,active);
     }
     if(!active&&!loading&&!share){
       g.fillStyle=options.phase==='disconnected'||options.phase==='lost'?'#0a091160':'#07090e26';
       g.fillRect(0,-h/scale,1280,h*2/scale);
     }
   }
   function invalidate(){
     if(!closed&&seen&&!document.hidden&&!raf)raf=requestAnimationFrame(frame);
   }
   function frame(now){
     raf=0;
     if(closed||!seen||document.hidden)return;
     const moving=!options.paused&&(hashing()||preparing()||
       options.phase==='mining'&&(age(reply)<2.5||age('job')<1.6));
     if(moving&&last!==null&&now<due-1){invalidate();return;}
     const dt=last!==null?clamp((now-last)*.001,0,.12):0;
     if(moving){
       // At full worker capacity leave more time for hashing. Carry the
       // fractional frame deadline across refreshes, but skip missed frames.
       const full=hashing()&&options.capacity>0&&options.threads>=options.capacity;
       const interval=1000/(options.android?12:full?20:30);
       due=(last===null||now-due>interval/2?now:due)+interval;
       last=now;
       clock+=dt;
       if(hashing()){
         // A logarithmic curve keeps small and large CPUs readable.
         const desired=clamp(.32+.41*Math.log2(1+options.rate/1300),.32,2.7);
         velocity+=(desired-velocity)*(1-Math.exp(-4*dt));
         travel+=dt*velocity;
       }
       if(preparing())build+=dt;
     }else last=null;
     paint();
     if(moving)invalidate();
   }
   function visibility(){
     if(document.hidden||!seen){cancelAnimationFrame(raf);raf=0;last=null;pulses={};reply=null;}
     else invalidate();
   }
   const resize=new ResizeObserver(invalidate);resize.observe(canvas);
   const watch=new IntersectionObserver(entries=>{seen=entries[0].isIntersecting;visibility();});
   watch.observe(canvas);document.addEventListener('visibilitychange',visibility);
   function reset(){pulses={};reply=null;last=null;travel=clock=build=0;velocity=1;invalidate();}
   return {
     update(next){
       const changed=Object.keys(next).some(k=>next[k]!==options[k]);
       if(next.paused!==options.paused||next.phase!==options.phase&&next.phase!=='mining'){pulses={};reply=null;last=null;}
       options=next;if(changed)invalidate();
     },
     event(kind,delta){
       if(options.paused||!seen||document.hidden)return;
       pulses[kind]=clock;
       if(kind==='accepted'||kind==='rejected'){reply=kind;amount=delta;}
       invalidate();
     },
     reset,
     destroy(){closed=true;cancelAnimationFrame(raf);resize.disconnect();watch.disconnect();document.removeEventListener('visibilitychange',visibility);}
   };
 }
 return Object.freeze({attach});
})();
