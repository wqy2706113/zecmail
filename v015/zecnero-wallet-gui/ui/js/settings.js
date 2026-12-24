(function () {
  'use strict';
  var BACK_FROM_SETTINGS = { wallet: 'wallet.html', unlock: 'unlock.html', welcome: 'welcome.html' };
  var ACCENT = '#F26822';
  var NETS = [['Mainnet', 'https://rpc.zecnero.org'], ['Testnet', 'https://node.zecnero.org'], ['Regtest', '']];
  // What a node you do not run learns, and what it cannot. Kept in one place
  // so the settings page and the docs say the same thing.
  var PRIVACY = 'What the public node (or any node you do not run) can see: your IP address; each transaction you ' +
    'send, and when; and your transparent addresses with their balances and history, because the wallet looks ' +
    'up their coins by address, so the node can tell they belong together. It also sees which blocks the wallet ' +
    'downloads, which shows roughly when the wallet was created. What it cannot see: your keys or recovery ' +
    'phrase, which shielded addresses and notes are yours, your shielded balance, or the amounts and memos of ' +
    'shielded transactions, which stay encrypted. The scan for your coins and all signing happen on this ' +
    'computer. The public node is run by the Zecnero project behind Cloudflare, so both can see the same. For ' +
    'full privacy, run your own node.';
  var OWN_PRIVACY = 'With your own node nothing leaves this computer except what your node shares with the ' +
    'network: the transactions you send. Your keys, the scan for your coins and signing stay here.';

  const tr = (en,zh,ko) => ({'zh-CN':zh,'ko-KR':ko}[window.ZecI18n.locale()] || en);
  function nodeStatus(r) {
    const fallback=tr('Check the installation, or choose a public or custom node.','请检查安装，或改用公共节点或自定义节点。','설치를 확인하거나 공용 또는 사용자 지정 노드를 선택하세요.');
    const id=r?.phase;
    if(!id || id==='off')return tr('Save to start the full node','保存设置后启动全节点','저장하여 전체 노드 시작');
    if(id==='running') return ['zecnerod 1.0.1',tr('Height','区块高度','높이')+' '+(r.blocks??'–'),
      tr('Peers','连接节点','피어')+' '+(r.peers??'–')].join(' · ');
    return ({
      starting:tr('Starting the local node…','正在启动本机节点…','로컬 노드 시작 중…'),
      offline:tr('Waiting for local RPC. Check WSL networking on Windows.','等待本机 RPC 响应。Windows 请检查 WSL 网络。','로컬 RPC 대기 중. Windows에서는 WSL 네트워크를 확인하세요.'),
      port:tr('Port 38732 or 38733 is in use.','端口 38732 或 38733 已占用。','포트 38732 또는 38733 사용 중.'),
      wsl:tr('Unable to start WSL. Install WSL 2 with Ubuntu or choose a different node.','无法启动 WSL。请安装 WSL 2 和 Ubuntu，或选择其他节点。','WSL 시작 실패. Ubuntu가 설치된 WSL 2 또는 다른 노드를 선택하세요.'),
      nonRoot:tr('Start WSL as a regular Linux user.','请将 WSL 默认用户设置为非 root 用户。','일반 사용자로 WSL을 시작하세요.'),
      space:tr('Insufficient free space on the node disk.','节点磁盘空间不足。','노드 저장 공간이 부족합니다.'),
      locked:tr('The node directory is in use.','节点目录正在使用中。','노드 폴더가 사용 중입니다.'),
      digest:tr('Node integrity check failed.','全节点文件校验失败。','노드 무결성 검사 실패.'),
      storage:tr('Cannot open the private node folder.','无法打开节点专用目录。','노드 전용 폴더를 열 수 없습니다.'),
      incompatible:tr('Unsupported system. On Windows, use Ubuntu 22.04 or later in WSL 2.','系统不兼容。Windows 建议使用 WSL 2 和 Ubuntu 22.04 或更高版本。','지원되지 않는 시스템입니다. WSL 2에서 Ubuntu 22.04 이상을 사용하세요.'),
      exited:tr('The node stopped. Save to retry, check for an update or switch nodes.','节点已停止。可保存重试、检查更新或切换节点。','노드 중지됨. 다시 저장하거나 업데이트 또는 다른 노드를 확인하세요.')
    })[id] || fallback;
  }
  class Component extends DCLogic {
    mounted() {
      var self = this;
      const poll=async()=>{
        if (self.state.supported && self.state.mode==='BuiltIn' && !document.hidden) {
          try { const s=await api('app_state'); const msg=nodeStatus(s.nodeRuntime);
            if(msg!==self.state.nodeState)self.setState({nodeState:msg});
          }catch(_){}
        }
      };
      const timer=setInterval(poll,3000);
      window.addEventListener('pagehide',()=>clearInterval(timer),{once:true});
      api('settings_get').then(function (s) {
        if (self.state.net) return;
        setNetwork(s.network);
        self.setState({
          net: s.network, mode: s.managed ? 'BuiltIn' : s.nodeMode, supported: !!s.managedAvailable, port: String(s.rpcPort), cookie: s.cookiePath || '',
          url: s.customUrl || '', nets: s.networks, cb: !!s.allowUnshieldedCoinbase, loaded: true
        });
      }, function (e) { self.setState({ msg: e.message, bad: true }); });
    }
    // Each network has its own node settings: picking one shows what was
    // last saved for it, and nothing typed for the network left behind.
    pickNet(net) {
      var self = this;
      self.setState({ net: net, mode: null, port: '', cookie: '', url: '', cb: false, fresh: true, loaded: false, msg: '', bad: false });
      api('settings_get', { network: net }).then(function (s) {
        if (self.state.net !== s.network) return;
        self.setState({
          mode: s.managed ? 'BuiltIn' : s.nodeMode, supported: !!s.managedAvailable, port: String(s.rpcPort), cookie: s.cookiePath || '', url: s.customUrl || '',
          cb: !!s.allowUnshieldedCoinbase, fresh: true, loaded: true
        });
      }, function (e) { self.setState({ msg: e.message, bad: true }); });
    }
    // Keeps what was typed in fields that the next render may hide.
    keep() {
      var st = { fresh: false };
      var p = document.getElementById('port'), c = document.getElementById('cookie'), u = document.getElementById('nodeurl');
      if (p) st.port = p.value;
      if (c) st.cookie = c.value;
      if (u) st.url = u.value;
      var cb = document.getElementById('cbspend');
      if (cb) st.cb = !!cb.checked;
      return st;
    }
    renderVals() {
      var st = this.state;
      var self = this;
      var net = st.net || 'Mainnet';
      var nets = st.nets || NETS;
      var publicUrl = (nets.filter(function (n) { return n[0] === net; })[0] || [net, ''])[1];
      var hasPublic = !!publicUrl;
      var mode = st.mode || 'OwnNode';
      if (mode === 'Public' && !hasPublic) mode = 'OwnNode';
      var modes = (st.supported && net==='Mainnet' ? [['BuiltIn',
        tr('Built-in full node','内置全节点','내장 전체 노드'),
        tr('Local validation · 127.0.0.1:38732','本机独立验证 · 127.0.0.1:38732','로컬 검증 · 127.0.0.1:38732')]] : []).concat([
        ['OwnNode', window.ZecI18n.t('My own node'), window.ZecI18n.t('zecnerod on this computer (127.0.0.1), with its cookie file. The most private.')],
        ['Custom', window.ZecI18n.t('Custom node URL'), window.ZecI18n.t('A node you trust elsewhere: https:// only (http:// only for 127.0.0.1).')],
        ['Public', window.ZecI18n.t('Public node'), hasPublic
          ? window.ZecI18n.t('Nothing to install. The wallet talks to ') + publicUrl.replace(/^https?:\/\//, '') +
            (/^http:/.test(publicUrl) ? '.' : window.ZecI18n.t(' over an encrypted connection.'))
          : window.ZecI18n.t('There is no public node for ') + net + '.']
      ]).map(function (m) {
        var on = mode === m[0];
        var off = !st.loaded || !!st.busy || (m[0] === 'Public' && !hasPublic);
        return {
          id: 'mode-' + m[0].toLowerCase(), label: m[1], note: m[2], on: on ? 'true' : 'false', off: off,
          bg: on ? '#2A2A2A' : 'transparent', border: on ? ACCENT : '#4D4D4D', dot: on ? ACCENT : 'transparent',
          pick: function () { var k = self.keep(); k.mode = m[0]; k.msg = ''; self.setState(k); }
        };
      });
      return {
        mailSettings: new URLSearchParams(location.search).get('from') === 'wallet',
        accent: ACCENT, badge: BADGE, busy: !!st.busy || !st.loaded,
        lead: window.ZecI18n.t('Choose how the wallet reaches the Zecnero network. In every case your keys, the scan for your coins and signing stay on this computer.'),
        port: st.port || '', cookie: st.cookie || '', customUrl: st.url || '',
        nets: nets.map(function (n) {
          var on = net === n[0];
          return {
            label: n[0], on: on ? 'true' : 'false',
            bg: on ? ACCENT : 'transparent', fg: on ? '#1A1A1A' : '#D9D9D9',
            pick: function () { if (n[0] !== net) self.pickNet(n[0]); }
          };
        }),
        netNote: net === 'Regtest' ? window.ZecI18n.t('Regtest is for local testing against your own node only.')
          : net === 'Mainnet' ? window.ZecI18n.t('The Zecnero main network. This wallet is in beta: keep only small amounts in it.')
            : window.ZecI18n.t('The public Zecnero test network. Test coins have no value.'),
        modes: modes,
        isBuiltIn: mode==='BuiltIn', nodeState: st.nodeState || nodeStatus(),
        nodeHelp:tr('The node runs while Zecmail is open. Allow 20 GB of free disk space for initial sync and room for growth. Windows requires a configured WSL distribution. No automatic switch to public RPC.',
         '节点随应用启动和退出。首次同步请预留 20 GB，并留出后续增长空间。Windows 需要已配置的 WSL 环境。不会自动改用公共节点。',
         '앱이 열려 있는 동안 노드가 실행됩니다. 초기 동기화에 20 GB 이상이 필요합니다. Windows에는 WSL 배포판이 필요합니다. 공용 노드로 자동 전환하지 않습니다.'),
        isOwn: mode === 'OwnNode', isCustom: mode === 'Custom',
        privacy: window.ZecI18n.t((mode === 'OwnNode' || mode === 'BuiltIn') ? OWN_PRIVACY : PRIVACY),
        cbChecked: !!st.cb, debugOption: net !== 'Mainnet', fresh: st.fresh ? 'true' : null,
        msg: window.ZecI18n.display(st.msg || ''), msgColor: st.bad ? '#E8A090' : ACCENT,
        // Explicit routes: back returns to the screen that opened Settings.
        back: function () { go(BACK_FROM_SETTINGS[new URLSearchParams(location.search).get('from')] || 'index.html'); },
        save: function () {
          if (!st.loaded || st.busy) return;
          var k = self.keep();
          var port = (k.port !== undefined ? k.port : (st.port || '')).trim();
          var cookie = (k.cookie !== undefined ? k.cookie : (st.cookie || '')).trim();
          var url = (k.url !== undefined ? k.url : (st.url || '')).trim();
          var cb = k.cb !== undefined ? k.cb : !!st.cb;
          if (mode === 'OwnNode' && (!/^[0-9]{1,5}$/.test(port) || Number(port) < 1 || Number(port) > 65535)) {
            self.setState({ msg: 'Port must be a number from 1 to 65535.', bad: true, port: port, cookie: cookie }); return;
          }
          if (mode === 'Custom' && !url) {
            self.setState({ msg: 'Enter the node’s address, starting with https://.', bad: true }); return;
          }
          self.setState({ busy: true, msg: 'Connecting…', bad: false, port: port, cookie: cookie, url: url, cb: cb, mode: mode });
          api('settings_set', { settings: {
            network: net, managed: mode === 'BuiltIn', nodeMode: mode === 'BuiltIn' ? 'OwnNode' : mode, rpcPort: Number(port) || 0, cookiePath: cookie, customUrl: url,
            allowUnshieldedCoinbase: cb && net !== 'Mainnet', publicUrl: ''
          } })
            .then(function () { setNetwork(net); if(mode==='BuiltIn'){self.setState({nodeState:nodeStatus({phase:'starting'})});return tr('Saved','已保存','저장됨');} return api('node_test'); })
            .then(function (r) { self.setState({ busy: false, bad: false, msg: r }); },
              function (e) { self.setState({ busy: false, bad: true, msg: e.message }); });
        }
      };
    }
  }
  mountDC({ Component: Component });
})();
