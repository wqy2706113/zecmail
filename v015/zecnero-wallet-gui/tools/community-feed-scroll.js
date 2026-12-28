// Run in the main Community feed of an offline UI fixture with at least 50 posts.
// The returned promise rejects if pagination loses the reader's place.
(async () => {
  const timeline = document.getElementById('timeline');
  const more = timeline.querySelector(':scope > button.more');
  const measure = () => [...timeline.querySelectorAll(':scope > article')].map(article => {
    const { top, bottom } = article.getBoundingClientRect();
    return { id: article.querySelector('.post-body').id, top, bottom };
  });
  const settle = async () => {
    let previous;
    for (let i = 0; i < 6; i++) {
      await new Promise(resolve => setTimeout(resolve, 850));
      const posts = measure();
      if (JSON.stringify(posts) === JSON.stringify(previous)) return posts;
      previous = posts;
    }
    throw new Error('Feed layout did not settle');
  };

  await document.fonts.ready;
  more.scrollIntoView({ block: 'end', behavior: 'instant' });
  const before = await settle();
  const anchor = before.find(post => post.bottom > 0 && post.top < innerHeight);
  if (!anchor || before.length !== 25 || scrollY < 100) throw new Error('Invalid feed fixture');
  const start = scrollY;
  more.click();
  const after = await settle();
  if (after.length !== 50 || new Set(after.map(post => post.id)).size !== 50 ||
      before.some((post, index) => post.id !== after[index].id)) {
    throw new Error('Expected 25 additional posts in the same feed');
  }
  const replacement = after.find(post => post.id === anchor.id);
  const drift = replacement.top - anchor.top;
  const result = { id: anchor.id, counts: [before.length, after.length],
    scroll: [start, scrollY], top: [anchor.top, replacement.top], drift };
  if (Math.abs(drift) > 2) throw new Error(JSON.stringify(result));
  return result;
})()
