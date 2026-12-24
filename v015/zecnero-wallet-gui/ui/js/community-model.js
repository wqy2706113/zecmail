/* Pure projections over the verified ZSOCIAL1 log. Inputs are in protocol order. */
(function (root) {
  'use strict';
  const DAY = 86400;
  const boards = Object.freeze(['frequency', 'deep-web', 'ghost-files', 'cypherpunk', 'midnight']);
  const prefix = '#ZecMail/';
  function encodeBoard(board, text) {
    if (!boards.includes(board)) throw new RangeError('Unknown board');
    return prefix + board + '\n' + text;
  }
  function decodeBoard(text) {
    if (text.startsWith(prefix)) {
      const end = text.indexOf('\n');
      const board = text.slice(prefix.length, end);
      if (end >= 0 && boards.includes(board)) return { board, text: text.slice(end + 1) };
    }
    return { board: boards[0], text };
  }

  // Keep the signed events intact. Resolve ancestry before applying local filters
  // so two readers with different block lists still see the same board assignment.
  function projectPosts(events) {
    const rows = new Map();
    for (const e of events) {
      if (e.kind === 'post') rows.set(e.id, { ...e, ...decodeBoard(e.text) });
      if (e.kind === 'reply' || e.kind === 'repost') rows.set(e.id, { ...e, board: null });
    }
    for (const row of rows.values()) {
      if (row.board) continue;
      const path = [];
      let node = row;
      while (node && !node.board) {
        path.push(node);
        node.board = boards[0]; // A cycle stops here. Missing parents also use Frequency.
        node = rows.get(node.target);
      }
      for (const child of path) child.board = node?.board || boards[0];
    }
    return rows;
  }
  const newest = (a, b) => b.created - a.created || b.seq - a.seq ||
    (a.id === b.id ? 0 : a.id > b.id ? -1 : 1);
  const tags = text => new Set((text.match(/#[\p{L}\p{N}_-]+/gu) || []).map(term => term.toLowerCase()));

  // The wallet computes the fee. Render its integer amount exactly and
  // require that the proposed event still matches the user's entire draft.
  function previewFee(snapshot, draft, quote) {
    const event = quote?.event;
    if (!snapshot.chain || !event || !quote.id || quote.network !== snapshot.network ||
        event.network !== snapshot.network || event.author !== snapshot.me ||
        event.kind !== draft.kind || event.target !== (draft.target || '') ||
        event.text !== (draft.text || '') || !Array.isArray(event.media) ||
        !Number.isSafeInteger(quote.fee) || quote.fee <= 0 ||
        !Number.isInteger(quote.parts) || quote.parts < 1 || quote.parts > 40) return '';
    const media = draft.media || [];
    if (event.media.length !== media.length ||
        event.media.some((m, i) => ['cid', 'thumb', 'width', 'height'].some(k => m[k] !== media[i][k]))) return '';
    if (!!event.profile !== !!draft.profile) return '';
    if (event.profile) {
      if (['name', 'bio', 'avatar', 'banner', 'tip'].some(k => event.profile[k] !== draft.profile[k])) return '';
      // The backend serializes the verified public card in struct field order.
      const sorted = (_, x) => x && typeof x === 'object' && !Array.isArray(x)
        ? Object.fromEntries(Object.keys(x).sort().map(key => [key, x[key]])) : x;
      try {
        const card = value => value ? JSON.stringify(JSON.parse(value), sorted) : '';
        if (card(event.profile.mail) !== card(draft.profile.mail)) return '';
      } catch (_) { return ''; }
    }
    const amount = String(quote.fee).padStart(9, '0');
    return amount.slice(0, -8) + '.' + amount.slice(-8) + ' ZMR';
  }

  function build(snapshot, now = Date.now() / 1000) {
    const { me } = snapshot;
    const height = e => snapshot.chain_heights?.[e.id] || Number.MAX_SAFE_INTEGER;
    const oldest = (a, b) => height(a) - height(b) || newest(b, a);
    const confirmed = new Set(snapshot.chain_ids);
    const pending = new Set(snapshot.chain_pending);
    const events = snapshot.chain ? snapshot.events.filter(e => confirmed.has(e.id) || pending.has(e.id)) : snapshot.events;
    const blocked = new Set(snapshot.blocked);
    const hidden = new Set(snapshot.reports);
    const muted = snapshot.filters.map(t => t.trim().toLowerCase()).filter(Boolean);
    const byId = new Map(events.map(e => [e.id, e]));
    const projected = projectPosts(events);
    const profiles = new Map(), follows = new Map(), reactions = new Map(), users = new Set([me]);
    const posts = new Map(), stats = new Map(), notifications = [];
    const visible = text => !muted.some(term => text.toLowerCase().includes(term));
    for (const e of events) {
      if (e.kind === 'delete' && byId.get(e.target)?.author === e.author) hidden.add(e.target);
    }
    for (const e of events) {
      if (blocked.has(e.author)) continue;
      users.add(e.author);
      if (e.kind === 'profile') {
        const p = e.profile;
        if (hidden.has(e.id) || !visible(p.name + '\n' + p.bio)) profiles.delete(e.author);
        else profiles.set(e.author, p);
      }
      // Resolve each pair only once, so replaying interactions cannot inflate counts.
      const key = e.author + '/' + e.target;
      if (e.kind === 'follow' && !blocked.has(e.target) && !hidden.has(e.id)) {
        follows.set(key, e);
        users.add(e.target);
      }
      if (e.kind === 'unfollow') follows.delete(key);
      if (e.kind === 'reaction') {
        if (hidden.has(e.id)) reactions.delete(key);
        else reactions.set(key, e);
      }
      const post = projected.get(e.id);
      // A third-party sender could submit just a valid header and no caption or image.
      if (post?.kind === 'post' && post.text !== e.text && !post.text.trim() && !post.media?.length) continue;
      if (post && !hidden.has(e.id) && visible(post.text)) {
        posts.set(e.id, post);
        stats.set(e.id, { likes: new Map(), replies: [], reposts: [], people: new Set() });
      }
    }
    const following = new Map(), followers = new Map();
    function add(map, key, value) {
      if (!map.has(key)) map.set(key, new Set());
      map.get(key).add(value);
    }
    for (const e of follows.values()) {
      add(following, e.author, e.target);
      add(followers, e.target, e.author);
      if (e.target === me && e.author !== me) notifications.push(e);
    }
    for (const row of [...posts.values(), ...reactions.values()]) {
      const parent = posts.get(row.target);
      if (!parent) continue;
      const e = row.kind === 'reaction' ? { ...row, board: parent.board } : row;
      const stat = stats.get(parent.id);
      if (e.kind === 'reply') stat.replies.push(e);
      else if (e.kind === 'repost') stat.reposts.push(e);
      else if (e.kind === 'reaction') stat.likes.set(e.author, e);
      if (parent.author !== e.author) {
        stat.people.add(e.author);
        if (parent.author === me) notifications.push(e);
      }
    }
    const mine = following.get(me) || new Set();
    const scores = new Map();
    const topics = new Map(['all', ...boards].map(board => [board, new Map()]));
    const feed = [...posts.values()].filter(e => e.kind !== 'reply').sort(newest);
    for (const e of feed) {
      const s = stats.get(e.id);
      const hours = Math.max(0, now - e.created) / 3600;
      const count = rows => new Set(rows.map(r => r.author).filter(k => k !== e.author)).size;
      const likes = s.likes.size - Number(s.likes.has(e.author));
      const points = 1 + 2 * s.people.size + likes + 2 * count(s.replies) + 3 * count(s.reposts);
      scores.set(e.id, points / (2 + hours) ** 1.35);
      if (hours <= 168) {
        const scopes = [topics.get('all'), topics.get(e.board)];
        for (const term of tags(e.text)) {
          for (const counts of scopes) {
            counts.set(term, (counts.get(term) || 0) + 1);
          }
        }
      }
    }
    const top = new Map();
    for (const [board, counts] of topics) {
      top.set(board, [...counts].sort((a, b) => b[1] - a[1]).slice(0, 7));
    }
    const topicsFor = (board = 'all') => top.get(board) || [];
    function rank(mode, board = 'all') {
      const rows = board === 'all' ? feed : feed.filter(e => e.board === board);
      if (mode === 'oldest') return [...rows].sort(oldest);
      if (mode === 'following') return rows.filter(e => mine.has(e.author));
      const personal = mode === 'recommended' && snapshot.personalized;
      if (!personal && mode !== 'day' && mode !== 'week') return rows;
      const score = e => scores.get(e.id) * (personal && mine.has(e.author) ? 1.5 : 1);
      return rows.filter(e => e.created >= now - DAY * (mode === 'day' ? 1 : 7))
        .sort((a, b) => score(b) - score(a) || newest(a, b));
    }
    function search(query, board = 'all') {
      const q = query.trim().toLowerCase();
      const people = [...users].filter(key => key.includes(q) || profiles.get(key)?.name.toLowerCase().includes(q));
      const results = [...posts.values()].filter(e => (board === 'all' || e.board === board) &&
        (q.startsWith('#') ? tags(e.text).has(q) : e.text.toLowerCase().includes(q) ||
          (/^[a-f0-9]{8,64}$/.test(q) && e.id.startsWith(q)))).sort(newest);
      return { people, results };
    }
    function suggest() {
      if (!snapshot.personalized) return [];
      const counts = new Map();
      for (const friend of mine) {
        for (const key of following.get(friend) || []) {
          if (key !== me && !mine.has(key)) counts.set(key, (counts.get(key) || 0) + 1);
        }
      }
      return [...counts].sort((a, b) => b[1] - a[1]).slice(0, 5).map(([key]) => key);
    }
    // Iterative traversal keeps adversarially long reply chains off the call stack.
    function thread(id) {
      const seen = new Set([id]), stack = [], result = [];
      function push(key, depth) {
        const rows = stats.get(key)?.replies || [];
        for (let i = rows.length - 1; i >= 0; i--) stack.push({ post: rows[i], depth });
      }
      push(id, 1);
      while (stack.length) {
        const row = stack.pop();
        if (seen.has(row.post.id)) continue;
        seen.add(row.post.id);
        result.push(row);
        push(row.post.id, row.depth + 1);
      }
      return result;
    }
    return {
      profiles, posts, stats, mine, following, followers, notifications: notifications.sort(newest),
      confirmed, pending, byId,
      topics: topicsFor(), topicsFor,
      rank, search, suggest, thread, newest, oldest, scores
    };
  }
  root.CommunityModel = Object.freeze({ build, tags, previewFee, boards, encodeBoard, decodeBoard });
})(globalThis);
