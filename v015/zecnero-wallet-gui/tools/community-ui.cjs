const assert=require('node:assert/strict');
const {pathToFileURL}=require('node:url');
const {resolve}=require('node:path');
const {mkdir}=require('node:fs/promises');
// Optional offline browser test. Requires Playwright and Edge (or bundled Chromium outside Windows).
// Mock only the IPC boundary. Unexpected calls, network resources and script injection fail the test.
const {chromium}=require('playwright');
const community=pathToFileURL(resolve(__dirname,'../ui/community.html')).href;
const shots=process.env.ZECMAIL_UI_SHOTS;
const reading=process.env.ZECMAIL_UI_READING;
const language=process.env.ZECMAIL_UI_LANG||'zh-CN';
const dpr=shots?Number(process.env.ZECMAIL_UI_DPR||1):1;
assert.ok(['zh-CN','en','ko'].includes(language));
assert.ok(dpr>=1&&dpr<=3);
// All examples below belong to the isolated browser fixture, never the app.
const examples={
  frequency:{en:'Which one photo would you send to yourself ten years from now? #TimeCapsule',
    'zh-CN':'只给十年后的自己留一张照片，你会选哪张？ #时间胶囊',
    ko:'10년 후의 나에게 사진 한 장을 보낸다면 어떤 사진일까요? #타임캡슐'},
  'deep-web':{en:'Does anyone still keep a text-only homepage? #SmallWeb',
    'zh-CN':'还有人在维护自己的纯文本主页吗？ #小众网络',
    ko:'아직도 텍스트만으로 홈페이지를 꾸리는 분 있나요? #작은웹'},
  'ghost-files':{en:'I found an old radio recording. How do I identify the opening tune? #LostMedia',
    'zh-CN':'找到一段旧电台录音，怎么才能认出开场那首曲子？ #遗失媒体',
    ko:'오래된 라디오 녹음을 찾았어요. 첫 곡의 제목을 어떻게 알아낼까요? #잃어버린미디어'},
  cypherpunk:{en:'What details do you check before sharing a public photo? #Privacy',
    'zh-CN':'公开分享照片前，你会检查哪些容易暴露身份的细节？ #隐私',
    ko:'사진을 공개하기 전에 개인정보가 드러날 만한 부분을 어떻게 확인하세요? #프라이버시'},
  midnight:{en:'The city finally went quiet. What song are you playing tonight? #NightOwl',
    'zh-CN':'城市终于安静下来了。今晚你在听哪首歌？ #夜猫子',
    ko:'도시가 드디어 조용해졌네요. 오늘 밤엔 어떤 노래를 듣고 있나요? #올빼미'}
};
const boards=Object.keys(examples);
// The optional reading fixture puts a long story first without changing the default set.
const story={
  en:[
    'A radio station that only appeared at 2:17 a.m.',
    'I found an old cassette in the back of a drawer. Someone had crossed out the word “interview” and written a time in pencil. The tape starts with rain, then three notes on a piano.',
    'A voice says, “Leave one light on for the last train.” For the next twelve minutes you can hear trains pulling in, doors closing, the shuffle of feet. No music. No station ID.',
    'I checked an old timetable. The last train left just before midnight that year, but the first freight train came through at 2:17.',
    'Could this have been a sound art show? I would love to find a programme listing or a recording of those three notes. #LostMedia'
  ],
  'zh-CN':[
    '一座只在凌晨两点十七分出现的电台',
    '上周整理抽屉，翻出一盘旧磁带。标签上的「采访」被划掉了，旁边用铅笔写着一个时间。按下播放键，先是雨声，接着是三个轻轻的钢琴音。',
    '有人说了一句「请为末班车留一盏灯」。接下来的十二分钟全是火车进站、关门、脚步走远的声音。没有音乐，也没报台名。',
    '我去翻了那一年的时刻表。末班客车不到午夜就走了，第一列货车经过这里的时间，恰好是凌晨两点十七分。',
    '这会不会是一档声音艺术节目？如果你还留着当年的广播节目单，或者也听过那三个音，想听听你的线索。 #遗失媒体'
  ],
  ko:[
    '새벽 두 시 십칠 분에만 나타나는 라디오 방송국',
    '서랍을 정리하다 낡은 카세트테이프를 찾았어요. 라벨에 적힌 ‘인터뷰’라는 단어 위에 줄이 그어져 있고 옆에는 연필로 시간이 쓰여 있었어요. 빗소리 다음으로 피아노 음 세 개가 들렸습니다.',
    '누군가 “막차를 위해 불 하나를 남겨 주세요”라고 말했어요. 그 뒤 12분 동안 기차가 들어오고 문이 닫히고 발소리가 멀어져요. 음악도 방송국 이름도 없었어요.',
    '그해의 시간표를 찾아보니 막차는 자정 전에 떠났지만 첫 화물 열차가 역을 지난 시간이 바로 새벽 두 시 십칠 분이었어요.',
    '소리 예술을 소개하는 방송이었을까요? 혹시 그 시절 편성표가 있거나 그 세 음을 들어 본 분이 계신가요? #잃어버린미디어'
  ]
};
const readingLabels={en:['Read full post','Collapse post'],'zh-CN':['展开全文','收起全文'],ko:['전체 보기','접기']};
const boardTab=(page,slug)=>page.locator('button[data-board="'+slug+'"]');
const wire=slug=>'#ZecMail/'+slug+'\n';
const waitValue=(page,selector,text)=>page.waitForFunction(
  ([s,t])=>document.querySelector(s)?.textContent.trim()===t,[selector,text]);
async function layout(page,width,height){
  await page.setViewportSize({width,height});
  await page.evaluate(async()=>{await document.fonts.ready;await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)))});
  const report=await page.evaluate(()=>{
    const elements=['#toolbar h1','#network','#network-panel','#node-state','#node-height','#node-peers','#node-pending','#configure','#composer textarea','#post-board','#forum-rules','#composer .ipfs-trigger','#composer .controls .primary','#sync'];
    const clipped=elements.filter(selector=>{
      const el=document.querySelector(selector);
      if(!el)return true;
      const rect=el.getBoundingClientRect();
      return !rect.width||!rect.height||rect.left<-.5||rect.right>window.innerWidth+.5||
        (el.clientWidth>0&&el.scrollWidth>el.clientWidth+1);
    });
    return {clipped,width:Math.max(document.body.scrollWidth,document.documentElement.scrollWidth),lang:document.documentElement.lang};
  });
  assert.ok(report.width<=width,`Overflow in ${report.lang} at ${width} by ${report.width-width}px`);
  assert.deepEqual(report.clipped,[],`Clipped UI controls in ${report.lang} at ${width}: ${report.clipped}`);
}

async function checkRules(page){
  const read=()=>page.evaluate(()=>localStorage.getItem('zecmail.community.rules.v1'));
  const rules=page.locator('#community-rules[open]');
  await rules.waitFor();
  assert.match(await rules.innerText(),/IPFS/);
  assert.match(await rules.innerText(),/ZMR/);
  assert.equal(await read(),null);
  await page.keyboard.press('Escape');
  await rules.waitFor({state:'detached'});
  assert.equal(await read(),null);
  await page.click('#forum-rules');
  await page.click('#rules-ack');
  await rules.waitFor({state:'detached'});
  assert.equal(await read(),'read');
  await page.click('#forum-rules');
  assert.equal(await page.locator('#rules-ack').count(),0);
  await page.click('#rules-done');
  await rules.waitFor({state:'detached'});
  assert.deepEqual(await page.evaluate(()=>[window.attempts,window.ipfsCalls,window.published]),[[],[],[]]);
}

async function checkBoards(page,btn){
  assert.deepEqual(await page.locator('#post-board option').evaluateAll(opts=>opts.map(o=>o.value)),boards);
  assert.equal(await boardTab(page,'all').getAttribute('aria-pressed'),'true');
  const draft=page.locator('#composer textarea');
  await draft.fill('draft');
  for(const slug of boards){
    await boardTab(page,slug).click();
    assert.equal(await boardTab(page,slug).getAttribute('aria-pressed'),'true');
    assert.equal(await page.locator('#post-board').inputValue(),slug);
    assert.equal(await draft.inputValue(),'draft');
    assert.equal(await page.locator('#composer .controls small').textContent(),'5 / '+(4000-Buffer.byteLength(wire(slug)))+' B');
    // The only post has no wire prefix. Older clients' posts belong in Frequency.
    assert.equal(await page.locator('#timeline article').count(),slug==='frequency'?1:0);
  }
  await draft.fill('   ');
  await btn('Publish').click();
  assert.match(await page.locator('#message').innerText(),/Add text or an image/);
  // The body alone fits, but the signed marker takes it past the byte budget.
  await draft.fill('夜'.repeat(1330));
  await btn('Publish').click();
  assert.match(await page.locator('#message').innerText(),/Text too long/);
  assert.deepEqual(await page.evaluate(()=>window.published),[]);
  await draft.fill('');
  await boardTab(page,'all').click();
  assert.equal(await page.locator('#post-board').inputValue(),'frequency');
  assert.equal(await page.locator('article').count(),1);
}

async function checkCard(post,open,lang='en'){
  const toggle=post.locator('button.post-toggle');
  const body=post.locator('.post-body');
  const label=readingLabels[lang][Number(open)];
  assert.equal(await toggle.getAttribute('aria-expanded'),String(open));
  assert.equal(await toggle.getAttribute('aria-controls'),await body.getAttribute('id'));
  assert.equal(await toggle.locator('.post-hint').textContent(),label);
  assert.equal(await body.isVisible(),open);
  if(open)assert.equal(await body.locator('.post-collapse').textContent(),label);
  else assert.equal(await body.locator('.copy,.photo').count(),0);
}

async function checkNetwork(page){
  const expect=(id,text)=>waitValue(page,'#'+id,text);
  const scan=async(node={},chain={})=>{
    await page.evaluate(([n,c])=>{Object.assign(window.node,n);Object.assign(window.chain,c)},[node,chain]);
    await page.click('#sync');
  };
  await expect('node-state','Synced');
  await expect('node-height','6,237');
  await expect('node-peers','9');
  await expect('node-pending','0');
  await page.click('#node-info');
  const info=page.locator('.sync-details');
  assert.match(await info.innerText(),/Community scan height\s+6,237/);
  assert.match(await info.innerText(),/Connected peers\s+9/);
  await page.keyboard.press('Escape');
  await info.waitFor({state:'detached'});
  const bars=page.locator('#blocks button.block-bar');
  assert.equal(await bars.count(),12);
  assert.match(await bars.first().getAttribute('aria-label'),/6,226/);
  await bars.last().focus();
  await page.keyboard.press('Enter');
  await page.waitForSelector('dialog[open]');
  assert.ok((await page.locator('dialog[open]').innerText()).includes('6,237'));
  assert.equal(await page.locator('dialog[open] code').innerText(),(6237).toString(16).padStart(64,'0'));
  await page.keyboard.press('Escape');
  await page.waitForSelector('dialog[open]',{state:'detached'});
  // Refreshes must preserve the draft and must never initiate a publication.
  await boardTab(page,'cypherpunk').click();
  await page.fill('#composer textarea','unchanged draft');
  await scan({peers:null});
  await expect('node-peers','—');
  await scan({peers:0});
  await expect('node-peers','0');
  await scan({available:false,peers:9});
  await expect('node-state','Node offline');
  await expect('node-peers','—');
  await expect('node-height','—');
  await scan({available:true,synced:false,network_height:6240});
  await expect('node-state','Syncing…');
  await page.click('#node-info');
  assert.match(await info.innerText(),/Node's network estimate\s+6,240/);
  await page.keyboard.press('Escape');
  await info.waitFor({state:'detached'});
  await page.waitForSelector('#scan-progress:not([hidden])');
  assert.match(await page.locator('#node-detail').innerText(),/6,240/);
  assert.deepEqual(await page.locator('#scan-progress').evaluate(m=>[m.value,m.max]),[6237,6240]);
  await scan({synced:true,height:6240},{chain_height:6240,chain_tip:6240,chain_remaining:4810,chain_first:4811,chain_floor:1});
  await expect('node-height','6,240');
  await expect('node-state','Loading history');
  assert.match(await page.locator('#node-detail').innerText(),/4,810/);
  assert.deepEqual(await page.locator('#scan-progress').evaluate(m=>[m.value,m.max]),[1430,6240]);
  await page.click('#node-info');
  assert.match(await info.innerText(),/Scanned block range\s+4,811 – 6,240/);
  await page.keyboard.press('Escape');
  await info.waitFor({state:'detached'});
  await scan({},{chain_limited:true});
  await expect('node-state','History incomplete');
  await scan({},{chain_first:1,chain_remaining:0,chain_limited:false});
  await expect('node-state','Synced');
  assert.equal(await page.locator('#scan-progress').isVisible(),false);
  assert.match(await bars.last().getAttribute('aria-label'),/6,240/);
  assert.equal(await page.locator('#composer textarea').inputValue(),'unchanged draft');
  assert.equal(await page.locator('#post-board').inputValue(),'cypherpunk');
  assert.equal(await boardTab(page,'cypherpunk').getAttribute('aria-pressed'),'true');
  assert.deepEqual(await page.evaluate(()=>window.attempts),[]);
}

async function checkIPFS(page,btn){
  const calls=()=>page.evaluate(()=>window.ipfsCalls);
  const set=fields=>page.evaluate(fields=>Object.assign(window.ipfsFixture,fields),fields);
  const open=()=>page.click('#composer .ipfs-trigger');
  const close=()=>page.keyboard.press('Escape');
  const toggle=page.locator('.ipfs-panel[open] .ipfs-toggle');
  const panel=page.locator('.ipfs-panel[open]');
  const manualFields=page.locator('.ipfs-manual input:disabled');
  const file={name:'a.png',mimeType:'image/png',buffer:Buffer.from('test')};
  assert.deepEqual(await calls(),[]);
  await page.setInputFiles('#composer input[type=file]',file);
  assert.match(await page.locator('dialog .copy').innerText(),/External Kubo · http:\/\/127.0.0.1:5001/);
  await btn('Cancel').click();
  assert.equal(await page.locator('.preview').count(),0);
  await open();
  assert.match(await panel.innerText(),/locking the wallet or community stops the built-in node/);
  assert.match(await panel.innerText(),/stay on disk/);
  await toggle.click();
  const warning=page.locator('dialog[open] .copy');
  assert.match(await warning.innerText(),/IP address, Peer ID and the CIDs/);
  assert.match(await warning.innerText(),/temporarily cache/);
  await btn('Cancel').click();
  assert.deepEqual(await calls(),[]);
  await page.click('.ipfs-configure');
  assert.equal(await manualFields.count(),0);
  await page.click('.ipfs-manual .ipfs-trigger');
  await toggle.click();
  await set({pause:true});
  await btn('Agree and start').click();
  await waitValue(page,'.ipfs-panel .ipfs-toggle','Starting…');
  assert.ok(await toggle.isDisabled());
  assert.deepEqual(await calls(),[{op:'ipfs_start',approved:true}]);
  await page.evaluate(()=>window.resumeIPFS());
  await waitValue(page,'.ipfs-panel .ipfs-toggle','Stop node');
  assert.ok(await panel.locator('.ipfs-configure').isDisabled());
  await close();
  await panel.waitFor({state:'detached'});
  assert.equal(await manualFields.count(),2);
  await close();
  await page.setInputFiles('#composer input[type=file]',[file,{...file,name:'b.png'}]);
  assert.match(await warning.innerText(),/Built-in IPFS on this device · 2/);
  await btn('Upload').click();
  await page.waitForSelector('.preview:nth-child(2) .photo');
  await page.click('.preview .photo');
  await page.waitForSelector('.preview .photo img');
  await page.click('.preview .photo');
  await page.waitForSelector('.lightbox img');
  assert.equal(await page.locator('.keep-image').count(),0);
  await close();
  // Image-only posts still carry the board in the exact text signed by IPC.
  await page.selectOption('#post-board','ghost-files');
  await page.fill('#composer textarea','');
  await btn('Publish').click();
  const imagePost=page.locator('#timeline article').first();
  await checkCard(imagePost,false);
  assert.equal(await imagePost.locator('.post-images').textContent(),'2');
  await imagePost.locator('.post-toggle').click();
  const photo=page.locator('article .photo');
  await photo.nth(1).waitFor();
  const posted=await page.evaluate(()=>window.published.at(-1));
  assert.equal(posted.kind,'post');
  assert.equal(posted.media.length,2);
  assert.equal(posted.text,wire('ghost-files'));
  assert.doesNotMatch(await page.locator('#timeline').innerText(),/#ZecMail\//);
  await photo.nth(1).click();
  await page.waitForSelector('.lightbox .keep-image');
  assert.equal((await calls()).length,1);
  await page.click('.keep-image');
  assert.match(await warning.innerText(),/original and thumbnail pinned/);
  assert.match(await warning.innerText(),/Built-in IPFS on this device/);
  await btn('Cancel').click();
  assert.equal((await calls()).length,1);
  await page.click('.keep-image');
  await set({fail:true});
  await btn('Save and share').click();
  await waitValue(page,'.lightbox .keep-image','Retry');
  assert.match(await page.locator('.lightbox .modal-error').innerText(),/IPFS request failed/);
  await btn('Retry').click();
  await set({pause:true});
  await btn('Save and share').click();
  await waitValue(page,'.ipfs-receipt','Saving and sharing…');
  assert.ok(await page.locator('.keep-image').isDisabled());
  await page.evaluate(()=>window.resumeIPFS());
  await waitValue(page,'.ipfs-receipt','Saved and shared · 1,234 B');
  const pin={op:'keep_image',target:await page.evaluate(()=>window.lastPost),index:1,approved:true};
  assert.deepEqual((await calls()).slice(1),[pin,pin]);
  await close();
  await imagePost.locator('.post-toggle').click();
  await checkCard(imagePost,false);
  await open();
  await toggle.click();
  await waitValue(page,'.ipfs-panel .ipfs-toggle','Start node');
  assert.deepEqual((await calls()).at(-1),{op:'ipfs_stop'});
  await page.click('.ipfs-configure');
  assert.equal(await manualFields.count(),0);
  await page.getByLabel('Allow automatic image downloads via the active IPFS node or gateway').check();
  await page.evaluate(()=>{window.loads=[]});
  await btn('Save').click();
  // Switching the setting clears the image cache. Even with automatic downloads
  // enabled, a visible collapsed post must not request any IPFS data.
  await imagePost.scrollIntoViewIfNeeded();
  await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
  await checkCard(imagePost,false);
  assert.deepEqual(await page.evaluate(()=>window.loads),[]);
  await imagePost.locator('.post-toggle').click();
  await page.waitForSelector('article .photo img');
  assert.ok((await page.evaluate(()=>window.loads)).includes('thumb'));
  assert.equal((await calls()).length,4);
  await photo.first().click();
  await page.click('.keep-image');
  assert.match(await warning.innerText(),/External Kubo/);
  await btn('Save and share').click();
  await waitValue(page,'.ipfs-receipt','Saved and shared · 1,234 B');
  assert.deepEqual((await calls()).at(-1),{...pin,index:0});
  await close();
  await set({stopped:true});
  await open();
  assert.match(await panel.innerText(),/Stopped unexpectedly/);
  await page.click('.ipfs-manual-switch');
  await btn('Cancel').click();
  assert.equal((await calls()).length,5);
  await page.click('.ipfs-manual-switch');
  await page.click('dialog[open]:last-of-type .primary');
  await page.waitForSelector('.ipfs-configure:enabled');
  assert.deepEqual((await calls()).at(-1),{op:'ipfs_stop'});
  await close();
  await set({supported:false});
  await open();
  assert.ok(await toggle.isDisabled());
  assert.match(await panel.innerText(),/not included in this build/);
  assert.ok(await panel.locator('.ipfs-configure').isEnabled());
  await close();
  await set({supported:true});
}

async function checkBoardViews(page,lang){
  const posts=page.locator('#timeline article');
  assert.equal(await posts.count(),boards.length);
  assert.equal(await posts.locator('.post-toggle[aria-expanded=false]').count(),boards.length);
  assert.equal(await posts.locator('.copy').count(),0);
  const first=posts.first(),second=posts.nth(1);
  await checkCard(first,false,lang);
  assert.equal(await first.locator('.post-snippet').textContent(),examples.frequency[lang]);
  await first.locator('.post-toggle').press('Enter');
  await checkCard(first,true,lang);
  assert.equal(await first.locator('.copy').textContent(),examples.frequency[lang]);
  await second.locator('.post-toggle').click();
  await checkCard(first,false,lang);
  await checkCard(second,true,lang);
  assert.equal(await posts.locator('.post-toggle[aria-expanded=true]').count(),1);
  await second.locator('.post-toggle').press('Space');
  await checkCard(second,false,lang);
  assert.doesNotMatch(await page.locator('#space').textContent(),/#ZecMail\//);
  assert.equal(await page.locator('#explore .topic').count(),boards.length);
  await posts.last().locator('.post-board').click();
  assert.equal(await boardTab(page,'midnight').getAttribute('aria-pressed'),'true');
  for(const slug of boards){
    await boardTab(page,slug).click();
    assert.equal(await posts.count(),1);
    await checkCard(posts,false,lang);
    assert.equal(await posts.locator('.post-snippet').textContent(),examples[slug][lang]);
    await posts.locator('.post-toggle').click();
    assert.equal(await posts.locator('.copy').textContent(),examples[slug][lang]);
    assert.equal(await page.locator('#explore .excerpt').count(),1);
    assert.equal(await page.locator('#explore .topic').count(),1);
    assert.ok((await page.locator('#explore .topic').textContent()).toLowerCase()
      .startsWith(examples[slug][lang].slice(examples[slug][lang].indexOf('#')).toLowerCase()));
  }
  // A matching topic in another board must not leak into a scoped search.
  await page.fill('#search input',examples.frequency[lang].slice(examples.frequency[lang].indexOf('#')));
  await page.press('#search input','Enter');
  await page.waitForSelector('#timeline .caption');
  assert.equal(await posts.count(),0);
  await boardTab(page,'all').click();
  assert.equal(await posts.count(),1);
  await checkCard(posts,false,lang);
  await page.click('#timeline .caption button');
  assert.equal(await boardTab(page,'midnight').getAttribute('aria-pressed'),'true');
  await checkCard(posts,true,lang);
  await boardTab(page,'all').click();
  assert.equal(await posts.count(),boards.length);
  assert.equal(await posts.locator('.post-toggle[aria-expanded=true]').count(),0);
}

async function checkLongReading(page){
  const lang='zh-CN';
  await page.setViewportSize({width:360,height:550});
  await page.goto(community+'?fixture='+lang+'&reading=1');
  const first=page.locator('#timeline article').first();
  await first.waitFor();
  await checkCard(first,false,lang);
  assert.equal(await first.locator('.post-snippet').textContent(),story[lang][0]);
  assert.ok(!(await first.textContent()).includes(story[lang][1]));
  await first.locator('.post-toggle').click();
  await checkCard(first,true,lang);
  assert.equal(await first.locator('.copy').textContent(),story[lang].join('\n\n'));
  const bottom=first.locator('.post-collapse');
  await bottom.evaluate(el=>el.scrollIntoView({block:'center'}));
  assert.ok(await first.evaluate(el=>el.getBoundingClientRect().top<0));
  await bottom.click();
  await checkCard(first,false,lang);
  await page.waitForFunction(()=>{
    const toggle=document.querySelector('#timeline article .post-toggle');
    const rect=toggle.getBoundingClientRect();
    return rect.top>=0&&rect.bottom<=innerHeight&&document.activeElement===toggle;
  });
  // A date opens the conversation, independently of the list's reading state.
  await first.locator('.date').click();
  await page.waitForSelector('#timeline .caption');
  await checkCard(first,true,lang);
  await page.click('#timeline .caption button');
  await checkCard(first,false,lang);
  // A single unbroken Ghost Files post at the signed byte ceiling. The 160th
  // character takes two UTF-16 units and must not be cut in half in the preview.
  const prefix='a'.repeat(159)+'🌙';
  const text=prefix+'b'.repeat(3979-Buffer.byteLength(prefix));
  const signed=wire('ghost-files')+text;
  assert.equal(Buffer.byteLength(signed),4000);
  await page.evaluate(text=>{
    const seq=window.chain.events.length+1, id='fa'.repeat(32);
    window.chain.events.push({...window.chain.events[0],seq,id,text,created:Math.floor(Date.now()/1000)});
    window.chain.chain_ids.push(id);
  },signed);
  await page.click('#sync');
  await waitValue(page,'#timeline article .post-snippet',prefix+'…');
  assert.ok(await first.locator('.post-snippet').evaluate(el=>
    el.clientHeight<=2*parseFloat(getComputedStyle(el).lineHeight)+1));
  await first.locator('.post-snippet').click();
  await checkCard(first,true,lang);
  assert.equal(await first.locator('.copy').textContent(),text);
  assert.ok(await page.evaluate(()=>document.body.scrollWidth<=innerWidth));
  const next=page.locator('#timeline article').nth(1);
  await next.locator('.post-toggle').click();
  await checkCard(first,false,lang);
  await checkCard(next,true,lang);
  assert.ok(await next.evaluate(el=>{
    const rect=el.getBoundingClientRect();
    return rect.top>=0&&rect.top<=innerHeight-100;
  }));
  console.log('Reading checks passed for 3,979 bytes, no line breaks, focus return and article switching.');
  assert.deepEqual(await page.evaluate(()=>[window.attempts,window.published,window.loads]),[[],[],[]]);
}

async function checkLayouts(page){
  const viewports=[[1280,800],[1024,640],[960,800],[720,800],[390,844],[320,720]];
  for(const lang of ['en','zh-CN','ko']){
    await page.setViewportSize({width:1280,height:800});
    await page.goto(community+'?fixture='+lang);
    await page.waitForSelector('#network-panel[data-stage="synced"]');
    await waitValue(page,'#node-height','6,237');
    assert.equal(await page.locator('html').getAttribute('lang'),lang);
    assert.equal(await page.locator('.chart-info span').innerText(),
      {en:'Block #6,237','zh-CN':'区块 #6,237',ko:'블록 #6,237'}[lang]);
    assert.equal(await page.locator('#community-rules[open]').count(),0,'read rules should stay dismissed after reload');
    await checkBoardViews(page,lang);
    for(const [w,h] of viewports)await layout(page,w,h);
    await boardTab(page,'midnight').click();
    assert.equal(await page.locator('#post-board').inputValue(),'midnight');
    await boardTab(page,'all').click();
    await page.click('#forum-rules');
    const rules=page.locator('#community-rules[open]');
    assert.equal(await rules.locator('h2').innerText(),{en:'Community rules','zh-CN':'社区规则',ko:'커뮤니티 규칙'}[lang]);
    assert.ok(await rules.evaluate(el=>el.scrollWidth<=el.clientWidth+1&&el.getBoundingClientRect().width<=window.innerWidth));
    await page.click('#rules-done');
    await page.click('#composer .ipfs-trigger');
    const panel=page.locator('.ipfs-panel[open]');
    assert.ok((await panel.innerText()).includes({en:'Start node','zh-CN':'启用内置节点',ko:'내장 노드 시작'}[lang]));
    assert.ok(await panel.evaluate(el=>el.scrollWidth<=el.clientWidth+1));
    await page.keyboard.press('Escape');
    console.log(lang,viewports.map(([w])=>w));
  }
}

// Run with ZECMAIL_UI_SHOTS=<directory> to export the offline fixture instead of running assertions.
// Optional ZECMAIL_UI_SIZES=1280x800,390x844, ZECMAIL_UI_LANG=zh-CN|en|ko, ZECMAIL_UI_DPR=1..3,
// ZECMAIL_UI_BOARD=<slug>, ZECMAIL_UI_RULES=welcome, ZECMAIL_UI_IPFS=panel|privacy,
// or ZECMAIL_UI_READING=collapsed|expanded for the same long post in both states.
async function screenshots(page){
  await mkdir(shots,{recursive:true});
  await page.goto(community+'?fixture='+language+(reading?'&reading=1':''));
  await page.waitForSelector('#timeline article:nth-of-type(2)');
  await page.waitForSelector('#network-panel[data-stage="synced"]');
  const ipfs=process.env.ZECMAIL_UI_IPFS;
  const rules=process.env.ZECMAIL_UI_RULES;
  const board=process.env.ZECMAIL_UI_BOARD;
  const ack=page.locator('#rules-ack');
  await ack.waitFor();
  if(rules)assert.ok(rules==='welcome'&&!board&&!ipfs);
  else await ack.click();
  if(board){
    assert.ok(boards.includes(board));
    await boardTab(page,board).click();
  }
  if(reading){
    assert.ok(['collapsed','expanded'].includes(reading)&&!board&&!rules&&!ipfs);
    if(reading==='expanded')await page.locator('#timeline article .post-toggle').first().click();
  }
  if(ipfs){
    assert.ok(['panel','privacy'].includes(ipfs));
    await page.click('#composer .ipfs-trigger');
    await page.waitForSelector('.ipfs-toggle:enabled');
    if(ipfs==='privacy')await page.click('.ipfs-toggle');
  }
  for(const size of (process.env.ZECMAIL_UI_SIZES||'1280x800,390x844').split(',')){
    assert.match(size,/^\d{3,4}x\d{3,4}$/);
    const [width,height]=size.split('x').map(Number);
    await page.setViewportSize({width,height});
    await page.evaluate(()=>document.fonts.ready);
    if(reading)await page.locator('#timeline article').first().evaluate(el=>{
      window.scrollBy(0,el.getBoundingClientRect().top-72);
    });
    // Let text and canvas settle after a resize. Keep the fixture visible even if the layout is broken.
    await page.waitForTimeout(700);
    const variant=rules?'rules-':ipfs?ipfs+'-':board?board+'-':reading?reading+'-':'';
    const file=resolve(shots,`community-${variant}${language}-${size}.png`);
    await page.screenshot({path:file,animations:'disabled',fullPage:process.env.ZECMAIL_UI_FULL==='1'});
    console.log(file);
  }
}
(async()=>{
  const browser=await chromium.launch({channel:process.platform==='win32'?'msedge':undefined,headless:true,args:['--disable-background-networking','--no-first-run']});
  try{
    const page=await browser.newPage({viewport:{width:1280,height:800},offline:true,deviceScaleFactor:dpr});
    page.setDefaultTimeout(4000);
    const errors=[];
    page.on('pageerror', e=>{errors.push(e.message);console.log(e.message)});
    page.on('request',req=>{if(req.url().startsWith('http')) errors.push('unexpected '+req.url())});
    await page.addInitScript(({examples,story})=>{
      const params=new URL(location.href).searchParams;
      const fixture=params.get('fixture');
      if(fixture)localStorage.setItem('zecmail.ui.locale.v1',fixture);
      const me=fixture?'a2b9d6e4'.repeat(8):'a'.repeat(64), author='b'.repeat(64);
      const data={me,network:'regtest', events:[],saved:[],blocked:[],reports:[],filters:[],relays:[],kubo:'http://127.0.0.1:5001',gateway:'http://127.0.0.1:8080',personalized:false,auto_media:false,pending:0};
      function publish(author,req){
        const seq=data.events.length+1;
        data.events.push({id:String(seq),seq,author,created:Math.floor(Date.now()/1000),target:'',text:'',media:[],...req});
      }
      publish(author,{kind:'profile',profile:{name:'<img src=x onerror=alert(1)>',bio:'',avatar:'',banner:'',tip:'nuregtest1'+'u'.repeat(30),mail:''}});
      publish(author,{kind:'post',text:'<script>throw Error(1)</script> #Test #社区'});
      let opened=Boolean(fixture), quote;
      const now=Math.floor(Date.now()/1000);
      const chain={events:[],chain_pending:[],chain_ids:[],chain_tip:6237,chain_height:6237,chain_remaining:0,chain_blocks:[]};
      const node={network:'regtest',available:true,height:6237,network_height:6237,peers:9,synced:true};
      function recentBlocks(){
        chain.chain_blocks=[3,7,2,8,5,1,4,6,3,5,8,2].map((txs,i)=>{
          const height=chain.chain_height-i;
          return {height,time:now-24-i*73,txs,hash:height.toString(16).padStart(64,'0')};
        });
      }
      recentBlocks();
      if(fixture){
        data.chain=true;
        for(const [slug,locale] of Object.entries(examples)){
          const seq=chain.events.length+1,id=String(seq).repeat(64);
          const long=slug==='ghost-files'&&params.has('reading');
          const text='#ZecMail/'+slug+'\n'+(long?story[fixture].join('\n\n'):locale[fixture]);
          chain.events.push({kind:'post',text,author:me,seq,id,created:now-(long?20:seq*90),target:'',media:[]});
          chain.chain_ids.push(id);
        }
      }
      Object.assign(window,{attempts:[],published:[],loads:[],mined:false,uncertain:false,node,chain});
      window.ipfsCalls=[];
      window.ipfsFixture={running:false,supported:true,stopped:false};
      const snapshot=()=>structuredClone(data.chain?{...data,...chain}:data);
      window.__TAURI__={core:{invoke:async (command,args)=>{
        if(command==='app_state')return {unlocked:true,needsBackup:false};
        if(command==='mail_network_status')return structuredClone(node);
        if(command==='wallet_overview')return {network:'regtest',shieldedTotal:'0.00 ZMR'};
        if(command!=='community')throw Error(command);
        const {req}=args;
        if(req.op==='status')return {exists:false,network:'regtest'};
        if(req.op==='open')opened=true;
        if(!opened)throw Error('Community locked');
        if(req.op.startsWith('ipfs_')||req.op==='keep_image'){
          const f=window.ipfsFixture;
          const status=()=>({running:f.running,supported:f.supported,stopped:f.stopped});
          if(req.op==='ipfs_status')return status();
          window.ipfsCalls.push(req);
          if(req.op!=='ipfs_stop'&&req.approved!==true)throw Error('Public sharing consent is required.');
          if(f.pause){
            f.pause=false;
            await new Promise(resolve=>{window.resumeIPFS=resolve});
          }
          if(f.fail){
            f.fail=false;
            throw Error('IPFS request failed. Check the configured node or gateway.');
          }
          if(req.op==='keep_image')return {bytes:1234};
          if(!['ipfs_start','ipfs_stop'].includes(req.op))throw Error(req.op);
          f.running=req.op==='ipfs_start';
          f.stopped=false;
          return status();
        }
        if(req.op==='publish'){
          if(data.chain)throw Error('unexpected local publish');
          window.published.push(req);
          publish(me,req);
          window.lastPost=data.events.at(-1).id;
        }
        if(req.op==='sync'){
          if(window.uncertain)throw Error('Wallet node unavailable');
          recentBlocks();
          if(window.mined)chain.chain_ids.push(...chain.chain_pending.splice(0));
          return {sent:0,received:0,errors:[]};
        }
        if(req.op==='chain_preview'&&window.limitedFunds) {
          throw Error('Not enough spendable funds: this needs 0.00020000 ZMR including the fee, 0.00010000 ZMR is spendable.');
        }
        if(req.op.startsWith('chain_'))window.attempts.push(req);
        if(req.op==='chain_preview'){
          const event={author:me,network:'regtest',created:1700000000,id:'chain-'+chain.events.length,seq:chain.events.length+1,media:[],text:'',target:'',...req};
          if(window.tamperBoard)event.text=event.text.replace('#ZecMail/midnight\n','#ZecMail/frequency\n');
          quote={id:'one-use',network:'regtest',fee:15000,total:15000,parts:2,event,
            memo_addresses:['nu1publicone','nu1publictwo']};
          if(window.extraCharge)quote.total++;
          return structuredClone(quote);
        }
        if(req.op==='chain_cancel'){
          if(req.id!==quote?.id)throw Error('invalid cancel');
          quote=null;
          return;
        }
        if(req.op==='chain_confirm'){
          if(req.id!==quote?.id||req.approved!==true)throw Error('invalid confirmation');
          chain.events.push(quote.event);
          chain.chain_pending.push(quote.event.id);
          quote=null;
          if(window.uncertain)throw Error('Community broadcast uncertain. Check wallet history before retrying.');
        }
        if(req.op==='save')data.saved=[req.target];
        if(req.op==='configure')Object.assign(data,req);
        if(req.op==='upload')return {cid:'abc',thumb:'thumb',width:1,height:1};
        if(req.op==='load'){
          window.loads.push(req.cid);
          return 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRdoAAAAASUVORK5CYII=';
        }
        return snapshot();
      }}};
    },{examples,story});
    if(shots){
      await screenshots(page);
      assert.deepEqual(errors,[]);
      return;
    }
    await page.goto(community);
    await page.fill('#password','1234567890');await page.fill('#confirm-password','1234567890');
    await page.click('#open');await page.waitForSelector('article');
    const btn=(label)=>page.getByRole('button',{name:label,exact:true});
    await checkRules(page);
    await checkBoards(page,btn);
    assert.equal(await page.locator('article script,article img[src=x]').count(),0);
    await btn('Tip ZMR').click();
    await page.waitForSelector('.tip-presets');
    assert.equal(await page.locator('.tip-presets button').count(),3);
    assert.ok((await page.locator('.zm-tip').innerText()).includes('0.00 ZMR'));
    await page.click('.zm-tip .tip-actions button:first-child');
    await page.click('[title=Like]');
    await page.waitForSelector('[title=Unlike]');
    await page.click('[title=Bookmark]');
    await checkCard(page.locator('article'),false);
    await btn('Reply').click();await page.fill('dialog textarea','a nested reply');await page.click('dialog button.primary');
    await page.waitForSelector('article.nested');
    await checkCard(page.locator('article').first(),true);
    assert.equal(await page.locator('article script,article img[src=x]').count(),0);
    assert.equal(await page.evaluate(()=>window.published.at(-1).text),'a nested reply');
    await btn('Community').click();
    await page.fill('#composer textarea','local post');
    await checkIPFS(page,btn);
    await btn('Profile').click();await btn('Edit profile').click();await page.fill('dialog input[placeholder=Nickname]','Test');
    await page.click('dialog button.primary');await page.waitForSelector('.profile .user');
    await btn('Settings').click();await page.locator('dialog input[type=checkbox]').last().check();await page.click('dialog button.primary');
    await btn('Community').click();await page.waitForSelector('#tabs button.active');
    await btn('Set up Zecnero').click();
    await page.getByLabel('Use Zecnero on-chain').check();
    await btn('Save').click();
    await page.waitForSelector('.chain-progress');
    assert.equal(await page.locator('article').count(),0);
    await checkNetwork(page);
    const draft='测试 <img src=x onerror=alert(1)>';
    await page.fill('#composer textarea',draft);
    await page.selectOption('#post-board','midnight');
    const destination=await page.locator('#post-board option:checked').textContent();
    // Protected funds cannot be used for posting. A rejected preview must
    // preserve the draft and must not offer a confirmation.
    await page.evaluate(()=>{window.limitedFunds=true});
    await btn('Review fee').click();
    await page.waitForFunction(()=>document.querySelector('#message').textContent.includes('protected for V2'));
    assert.equal(await page.locator('#composer textarea').inputValue(),draft);
    assert.equal(await page.locator('#post-board').inputValue(),'midnight');
    assert.equal(await btn('Review fee').isDisabled(),false);
    assert.equal(await btn('Confirm and broadcast').count(),0);
    assert.deepEqual(await page.evaluate(()=>window.attempts),[]);
    await page.evaluate(()=>{window.limitedFunds=false});
    // A post with an undisclosed extra charge must not reach confirmation.
    await page.evaluate(()=>{window.extraCharge=true});
    await btn('Review fee').click();
    await page.waitForFunction(()=>window.attempts.length===2);
    assert.deepEqual(await page.evaluate(()=>window.attempts.map(r=>r.op)),['chain_preview','chain_cancel']);
    assert.match(await page.locator('#message').innerText(),/Invalid on-chain preview/);
    assert.equal(await page.locator('.chain-fee').count(),0);
    await page.evaluate(()=>{window.extraCharge=false;window.attempts.length=0;});
    // Changing just the board in the signing response must fail closed.
    await page.evaluate(()=>{window.tamperBoard=true});
    await btn('Review fee').click();
    await page.waitForFunction(()=>window.attempts.length===2);
    assert.deepEqual(await page.evaluate(()=>window.attempts.map(r=>r.op)),['chain_preview','chain_cancel']);
    assert.match(await page.locator('#message').innerText(),/Invalid on-chain preview/);
    assert.equal(await page.locator('#composer textarea').inputValue(),draft);
    await page.evaluate(()=>{window.tamperBoard=false});
    await btn('Review fee').click();
    await page.waitForSelector('.chain-fee');
    assert.ok((await page.locator('.chain-fee').innerText()).includes('0.00015000 ZMR'));
    assert.match(await page.locator('.fee-breakdown').innerText(), /Zecmail service fee now\s+0\.00000000 ZMR/);
    await page.click('.fee-memos summary');
    assert.deepEqual(await page.locator('.fee-memos code').allInnerTexts(), ['nu1publicone','nu1publictwo']);
    assert.equal(await page.evaluate(()=>window.attempts.at(-1).text),wire('midnight')+draft);
    assert.ok((await page.locator('.chain-content .wire-marker').textContent()).includes(wire('midnight').trim()));
    assert.ok((await page.locator('.chain-content').innerText()).includes(destination));
    assert.equal(await page.locator('.chain-content img').count(),0);
    assert.equal(await page.locator('.chain-content .copy').innerText(),draft);
    assert.doesNotMatch(await page.locator('dialog[open]').last().innerText(),/IPFS|CID/);
    assert.match(await page.locator('dialog[open]').last().innerText(),/public forever/);
    assert.equal(await btn('Confirm and broadcast').isDisabled(),true);
    await page.keyboard.press('Escape');
    await page.waitForFunction(()=>window.attempts.length===4);
    assert.deepEqual(await page.evaluate(()=>window.attempts.slice(-2).map(r=>r.op)),['chain_preview','chain_cancel']);
    assert.equal(await page.locator('#composer textarea').inputValue(),draft);
    assert.equal(await page.locator('#post-board').inputValue(),'midnight');
    await btn('Review fee').click();
    await page.locator('dialog input[type=checkbox]').check();
    await btn('Confirm and broadcast').click();
    await waitValue(page,'#node-pending','1');
    await page.locator('article').getByText('Awaiting inclusion',{exact:true}).waitFor();
    await checkCard(page.locator('article'),false);
    await page.click('article .post-toggle');
    await checkCard(page.locator('article'),true);
    assert.equal(await page.locator('article .copy').textContent(),draft);
    assert.doesNotMatch(await page.locator('#timeline').textContent(),/#ZecMail\//);
    assert.equal(await page.locator('article [title=Like]').isDisabled(),true);
    assert.equal(await page.locator('#composer textarea').inputValue(),'');
    assert.deepEqual(await page.evaluate(()=>window.attempts.at(-1)),{op:'chain_confirm',id:'one-use',approved:true});
    await page.evaluate(()=>{window.mined=true});
    await btn('Sync now').click();
    await page.waitForSelector('article [title=Like]:enabled');
    await waitValue(page,'#node-pending','0');
    await page.locator('article').getByText('On-chain',{exact:true}).waitFor();
    await checkCard(page.locator('article'),true);
    assert.equal(await page.locator('article .copy').textContent(),draft);
    await page.click('[title=Like]');
    await btn('Cancel').click();
    await page.waitForFunction(()=>window.attempts.length===8);
    assert.deepEqual(await page.evaluate(()=>window.attempts.map(r=>r.op)),
      ['chain_preview','chain_cancel','chain_preview','chain_cancel','chain_preview','chain_confirm','chain_preview','chain_cancel']);
    await page.evaluate(()=>{window.uncertain=true});
    await page.fill('#composer textarea','Unknown broadcast');
    await btn('Review fee').click();
    await page.locator('dialog input[type=checkbox]').check();
    await btn('Confirm and broadcast').click();
    await page.waitForSelector('#message:not([hidden])');
    assert.match(await page.locator('#message').innerText(),/Do not send again/);
    await waitValue(page,'#node-pending','1');
    assert.match(await page.locator('article').filter({hasText:'Awaiting inclusion'}).innerText(),/Unknown broadcast/);
    await btn('Sync now').click();
    await waitValue(page,'#node-state','Sync failed');
    assert.match(await page.locator('#network-error').innerText(),/Wallet node unavailable/);
    assert.equal(await page.evaluate(()=>window.attempts.filter(r=>r.op==='chain_confirm').length),2);
    await page.setInputFiles('#composer input[type=file]',{name:'post.png',mimeType:'image/png',buffer:Buffer.from('fixture')});
    await btn('Upload').click();
    await page.waitForSelector('#composer .preview .photo');
    await btn('Review fee').click();
    await page.waitForSelector('.chain-fee');
    assert.match(await page.locator('.community-modal small.warn').first().innerText(),/Images are stored on IPFS.*CIDs/);
    await btn('Cancel').click();
    await page.click('#composer .preview .remove');
    await btn('Settings').click();
    await page.getByLabel('Use Zecnero on-chain').uncheck();
    await btn('Save').click();
    await page.locator('article .post-toggle').first().click();
    await page.waitForSelector('article .photo');
    for(const w of [960,720,390,320]){
      await page.setViewportSize({width:w,height:800});
      const size=await page.evaluate(()=>[document.body.scrollWidth,window.innerWidth]);console.log(size);
      assert.ok(size[0]<=size[1]);
    }
    await page.click('#menu');
    await page.waitForSelector('#nav.expanded');
    await page.selectOption('#language','ko');
    await page.waitForSelector('#gate:not([hidden])');
    assert.equal(await page.locator('#gate-title').innerText(),'커뮤니티 신원 생성');
    await page.selectOption('#language','zh-CN');await page.waitForSelector('#gate:not([hidden])');
    assert.equal(await page.locator('#gate-title').innerText(),'创建社区身份');
    await checkLayouts(page);
    await checkLongReading(page);
    assert.deepEqual(errors,[]);
    console.log('Community UI checks passed.');
  }finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1;});
