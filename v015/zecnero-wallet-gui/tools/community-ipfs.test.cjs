// Synthetic IPC only. No HTTP, P2P, or access to an actual profile.
const assert = require('node:assert/strict');
const test = require('node:test');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

function fixture(initial, fail = false) {
  const ctx = { window:{ZecI18n:{t:key=>key}}, document:{querySelectorAll:()=>[]}, setTimeout };
  vm.runInNewContext(fs.readFileSync(path.join(__dirname,'../ui/js/community-ipfs.js'),'utf8'),ctx);
  const calls = [];
  let status = initial;
  const view = ctx.window.communityIPFS({
    ipc: async (op, args) => {
      calls.push([op,args]);
      if (op === 'ipfs_status') return status;
      if (op === 'ipfs_auto') {
        if (fail) throw Error('failed to run Kubo');
        return status={...status,running:true};
      }
      throw Error('Unexpected request '+op);
    },
    manualNode:()=> 'http://127.0.0.1:5001',
    confirmAction: async ()=>false
  });
  return {view, calls};
}
test('unlocked desktop starts once without uploading or assuming upload consent', async () => {
  const {view,calls}=fixture({supported:true,autostart:true,running:false});
  await view.openSession();
  await view.openSession();
  assert.equal(await view.approveUpload(1),false);
  assert.deepEqual(calls.map(([op])=>op),['ipfs_status','ipfs_auto','ipfs_status','ipfs_status']);
  assert.equal(calls[1][1],undefined);
});
test('manual, stopped, unsupported and already running profiles stay unchanged',async () => {
  for (const status of [{supported:true,autostart:false},{supported:true,autostart:true,stopped:true},
                         {supported:false,autostart:false},{supported:true,autostart:true,running:true}]) {
    const {view,calls}=fixture(status);
    await view.openSession();
    assert.deepEqual(calls.map(([op])=>op),['ipfs_status']);
  }
});
test('failed automatic startup does not upload or silently restart on refresh',async () => {
  const {view,calls}=fixture({supported:true,autostart:true,running:false},true);
  await assert.rejects(view.openSession(),/failed to run Kubo/);
  await view.refresh();
  assert.deepEqual(calls.map(([op])=>op),['ipfs_status','ipfs_auto','ipfs_status']);
});
